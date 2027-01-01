//! A failed whole-page comparison can still have reliable readings at
//! individual word positions. Never splice the specialist's page into the
//! primary detector. Require both scales to read exactly the same letters.
use super::{
    OcrWord, aligns, candidates, invoke, parse_tsv, resolved_tesseract_language, supports,
};
use image::{DynamicImage, GenericImageView, imageops::FilterType};
use unicode_normalization::char::is_combining_mark;

mod padding;

// A reader can attach a shared comma or sentence mark to the word.
// Strip one terminal mark for script checks only. The printed mark must
// agree in all three observations, including the original.
fn parts(w: &OcrWord) -> (&str, &str) {
    let text = w.text.as_str();
    let stem = text
        .strip_suffix([',', '.', '।', '॥', '!', '?', ';', ':'])
        .unwrap_or(text);
    text.split_at(stem.len())
}

fn lexical(s: &str) -> bool {
    // Independent script evidence is available for these upright scripts.
    (2..=64).contains(&s.chars().count())
        && s.chars().all(|c| {
            matches!(c as u32, 0x900..=0xdff)
                && !c.is_numeric()
                && (c.is_alphabetic() || is_combining_mark(c))
        })
        && s.chars()
            .filter(|c| c.is_alphabetic() && !is_combining_mark(*c))
            .nth(1)
            .is_some()
}

fn uncertain(w: &OcrWord) -> bool {
    w.turn == 0 && !w.reread && (0.0..0.8).contains(&w.score) && lexical(parts(w).0)
}

fn reliable(w: &OcrWord, pack: &str) -> bool {
    let (stem, _) = parts(w);
    w.turn == 0
        && (0.8..=1.).contains(&w.score)
        && lexical(stem)
        && stem.chars().all(|c| supports(pack, c))
}

// Keep the page admission gates independent of punctuation recovery.
fn anchors(words: &[OcrWord], pack: &str) -> bool {
    words
        .iter()
        .filter(|w| parts(w).1.is_empty() && reliable(w, pack))
        .nth(23)
        .is_some()
}

pub(super) fn eligible(primary: &[OcrWord], words: &[OcrWord], pack: &str) -> bool {
    primary.len().saturating_mul(words.len()) <= 1_500_000
        && primary
            .iter()
            .filter(|w| parts(w).1.is_empty() && uncertain(w))
            .nth(3)
            .is_some()
        && anchors(words, pack)
}

fn unique(list: &[OcrWord], word: &OcrWord) -> Option<usize> {
    let mut matches = list
        .iter()
        .enumerate()
        .filter(|(_, candidate)| aligns(candidate, word));
    let (i, _) = matches.next()?;
    matches.next().is_none().then_some(i)
}

fn consistent(
    primary: &[OcrWord],
    first: &[OcrWord],
    second: &[OcrWord],
    pack: &str,
) -> Option<Vec<(usize, String)>> {
    let mut budget = 4_000_000usize;
    let mut changes = Vec::new();
    for (index, old) in primary.iter().enumerate().filter(|(_, w)| uncertain(w)) {
        // Charge every comparison before visiting the three lists, including
        // the reverse lookups that reject ambiguous and duplicate positions.
        budget = budget.checked_sub(
            first
                .len()
                .saturating_add(second.len())
                .saturating_add(2 * primary.len()),
        )?;
        let Some(a) = unique(first, old) else {
            continue;
        };
        let next = &first[a];
        if next.text == old.text || parts(old).1 != parts(next).1 || !reliable(next, pack) {
            continue;
        }
        let Some(b) = unique(second, old) else {
            continue;
        };
        let confirm = &second[b];
        if next.text == confirm.text
            && reliable(confirm, pack)
            && aligns(next, confirm)
            && unique(primary, next) == Some(index)
            && unique(primary, confirm) == Some(index)
        {
            changes.push((index, next.text.clone()));
        }
    }
    (!changes.is_empty()).then_some(changes)
}

pub(super) fn retry(
    image: &DynamicImage,
    primary: &[OcrWord],
    first: &[OcrWord],
    pack: &str,
) -> Option<Vec<(usize, String)>> {
    let (w, h) = image.dimensions();
    let longest = w.max(h);
    if !(1000..=6000).contains(&longest) || w.min(h) < 400 {
        return None;
    }
    // Keep the second view small. It must vote independently for a compatible
    // script before the mixed-language reader is allowed to run.
    let edge = if longest >= 1850 {
        (longest * 2 / 3).min(1700)
    } else {
        (longest * 3 / 2).min(2300)
    };
    let lang = resolved_tesseract_language(&format!("{pack}+eng")).ok()?;
    let small = image.resize(edge, edge, FilterType::Triangle);
    let file = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    small
        .save_with_format(file.path(), image::ImageFormat::Png)
        .ok()?;
    let osd = invoke(file.path(), &["stdout", "-l", "osd", "--psm", "0"], 15).ok()?;
    if !candidates(&osd)?.contains(&pack) {
        return None;
    }
    let mut second =
        parse_tsv(&invoke(file.path(), &super::super::tsv_args(&lang), 45).ok()?).ok()?;
    let (sx, sy) = (
        w as f32 / small.width() as f32,
        h as f32 / small.height() as f32,
    );
    for word in &mut second {
        for r in std::iter::once(&mut word.rect).chain(word.ink.iter_mut()) {
            for (coord, factor) in r.iter_mut().zip([sx, sy, sx, sy]) {
                *coord *= factor;
            }
        }
    }
    let mut changes = consistent(primary, first, &second, pack).unwrap_or_default();
    if pack == "ben" {
        padding::add(image, primary, first, &second, &mut changes);
        changes.sort_unstable_by_key(|v| v.0);
    }
    (!changes.is_empty()).then_some(changes)
}
