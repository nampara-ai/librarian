//! Optional script specialists for uncertain scans. Script detection proposes
//! a reader. The proposed reader must supply its own evidence on the same ink.
use super::{OcrWord, inventory, invoke, parse_tsv, resolved_tesseract_language};
use anyhow::{Result, ensure};
use image::DynamicImage;

const PACKS: &[(&str, &[&str])] = &[
    ("Arabic", &["ara"]),
    ("Hebrew", &["heb"]),
    ("Bengali", &["ben"]),
    ("Devanagari", &["hin", "mar"]),
    ("Kannada", &["kan", "sin"]),
    ("Sinhala", &["sin", "kan"]),
    ("Telugu", &["tel", "kan"]),
    ("Tamil", &["tam"]),
    ("Thai", &["tha"]),
    ("Greek", &["ell"]),
    ("Cyrillic", &["rus"]),
    ("Hangul", &["kor"]),
    ("Japanese", &["jpn"]),
    ("Han", &["chi_sim", "chi_tra"]),
];

pub(crate) fn check() -> Result<()> {
    let (languages, osd) = inventory()?;
    ensure!(osd, "Multilingual OCR needs Tesseract's osd.traineddata");
    ensure!(
        PACKS
            .iter()
            .any(|(_, packs)| packs.iter().any(|&p| languages.iter().any(|l| l == p))),
        "Install a matching Tesseract script pack for multilingual OCR"
    );
    Ok(())
}

fn candidates(output: &str) -> Option<&'static [&'static str]> {
    let field = |prefix| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(prefix).map(str::trim))
    };
    if field("Rotate:")? != "0" {
        return None;
    }
    let script = field("Script:")?;
    PACKS.iter().find(|(name, _)| *name == script).map(|x| x.1)
}

pub(crate) fn supports(pack: &str, c: char) -> bool {
    let n = c as u32;
    match pack {
        "ara" => (0x600..=0x6ff).contains(&n),
        "heb" => (0x590..=0x5ff).contains(&n),
        "ben" => (0x980..=0x9ff).contains(&n),
        "hin" | "mar" => (0x900..=0x97f).contains(&n),
        "kan" => (0xc80..=0xcff).contains(&n),
        "sin" => (0xd80..=0xdff).contains(&n),
        "tel" => (0xc00..=0xc7f).contains(&n),
        "tam" => (0xb80..=0xbff).contains(&n),
        "tha" => (0xe00..=0xe7f).contains(&n),
        "ell" => (0x370..=0x3ff).contains(&n),
        "rus" => (0x400..=0x52f).contains(&n),
        "kor" => (0xac00..=0xd7af).contains(&n),
        "jpn" => (0x3040..=0x30ff).contains(&n) || (0x3400..=0x9fff).contains(&n),
        "chi_sim" | "chi_tra" => (0x3400..=0x9fff).contains(&n),
        _ => false,
    }
}

fn letters(words: &[OcrWord]) -> impl Iterator<Item = char> + '_ {
    words
        .iter()
        .flat_map(|w| w.text.chars())
        .filter(|c| c.is_alphabetic())
}

fn mean(words: &[OcrWord]) -> f32 {
    words.iter().map(|w| w.score).sum::<f32>() / words.len().max(1) as f32
}

fn eligible(primary: &[OcrWord]) -> bool {
    if primary.len() < 8 || primary.iter().any(|w| w.turn != 0 && w.score >= 0.9) {
        return false;
    }
    let weak = mean(primary) < 0.80;
    let mut letters_seen = 0;
    let mut indic = 0;
    for c in letters(primary) {
        letters_seen += 1;
        indic += usize::from((0x900..=0xdff).contains(&(c as u32)));
    }
    letters_seen >= 40 && (weak || (indic * 2 >= letters_seen && mean(primary) < 0.9))
}

// Compare coverage separately from confidence. Paddle reports the weakest
// character of each word and Tesseract a word score. Their scales differ.
fn evidence(primary: &[OcrWord], words: &[OcrWord], pack: &str) -> Option<f32> {
    // Some TSV readers emit a box for every glyph or combining mark.
    // Inserting a word boundary at each box destroys the reading order of
    // attached marks. Keep the primary reading when segmentation collapses.
    let fragments = words
        .iter()
        .filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).take(2).count() < 2)
        .count();
    if words.len() > primary.len().saturating_mul(4) && 2 * fragments >= words.len() {
        return None;
    }
    let score = mean(words);
    if words.len() < 8
        || !score.is_finite()
        || score < 0.60
        || words.iter().filter(|w| w.score >= 0.75).count() * 2 < words.len()
    {
        return None;
    }
    let total = letters(words).count();
    let matching = letters(words).filter(|&c| supports(pack, c)).count();
    if matching < 32 || matching * 2 < total || total * 3 < letters(primary).count() * 2 {
        return None;
    }
    // Compare occupied areas at low resolution, tolerating one neighboring
    // tile in each direction. A dense single column must not displace a page.
    let mut size = [1.0_f32; 2];
    for w in primary.iter().chain(words) {
        if !w.rect.iter().all(|v| v.is_finite()) || w.rect[2] <= 0. || w.rect[3] <= 0. {
            return None;
        }
        for (axis, end) in size.iter_mut().enumerate() {
            *end = end.max(w.rect[axis] + w.rect[axis + 2]);
        }
    }
    let tile = |c: f32, axis: usize| ((c / size[axis]) * 16.).clamp(0., 15.) as usize;
    let mut tiles = [0_u32; 16];
    for w in words {
        let start = tile(w.rect[0], 0).saturating_sub(1);
        let last = (tile(w.rect[0] + w.rect[2], 0) + 1).min(15);
        let mask = (2_u32 << last) - (1_u32 << start);
        let top = tile(w.rect[1], 1).saturating_sub(1);
        let bottom = (tile(w.rect[1] + w.rect[3], 1) + 1).min(15);
        for row in &mut tiles[top..=bottom] {
            *row |= mask;
        }
    }
    let covered = primary
        .iter()
        .filter(|w| {
            let x = tile(w.rect[0] + w.rect[2] / 2., 0);
            let y = tile(w.rect[1] + w.rect[3] / 2., 1);
            tiles[y] & (1 << x) != 0
        })
        .count();
    if covered * 4 < primary.len() * 3 {
        return None;
    }
    let same_script =
        letters(primary).filter(|&c| supports(pack, c)).count() * 2 >= letters(primary).count();
    if same_script && mean(primary) >= 0.7 && score < 0.80 {
        return None;
    }
    // Protect confident amounts, dates and identifiers. Compare full digit
    // strings with multiplicity so that one amount cannot back two entries.
    let digits = |w: &OcrWord| {
        w.text
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    let mut present = std::collections::BTreeMap::new();
    for token in words.iter().map(digits).filter(|d| d.len() >= 3) {
        *present.entry(token).or_insert(0_usize) += 1;
    }
    for token in primary
        .iter()
        .filter(|w| w.score >= 0.95)
        .map(digits)
        .filter(|d| d.len() >= 3)
    {
        let count = present.get_mut(&token)?;
        *count = count.checked_sub(1)?;
    }
    Some(score)
}

pub(crate) fn language(sample: &DynamicImage) -> Option<&'static str> {
    let file = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    sample
        .save_with_format(file.path(), image::ImageFormat::Png)
        .ok()?;
    confident_packs(file.path())?.first().copied()
}

fn confident_packs(path: &std::path::Path) -> Option<&'static [&'static str]> {
    let osd = invoke(path, &["stdout", "-l", "osd", "--psm", "0"], 15).ok()?;
    let score = osd
        .lines()
        .find_map(|line| line.strip_prefix("Script confidence:"))?
        .trim()
        .parse::<f32>()
        .ok()?;
    if !score.is_finite() || score < 2.0 {
        return None;
    }
    candidates(&osd)
}

// A PDF face with a failed mapping supplies independent word locations.
// A script vote can nominate several packs. Require one clear reader, then
// check its words against the original locations in parse::mixed.
pub(crate) fn typeface(image: &DynamicImage) -> Option<(&'static str, String, Vec<OcrWord>)> {
    let file = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    image
        .save_with_format(file.path(), image::ImageFormat::Png)
        .ok()?;
    let packs = confident_packs(file.path())?;
    let (installed, _) = inventory().ok()?;
    let has = |name: &str| installed.iter().any(|p| p == name);
    let mut choice = None;
    for &pack in packs {
        // The native boxes here carry left-to-right ordering.
        if matches!(pack, "ara" | "heb") || !has(pack) {
            continue;
        }
        let language = if has("eng") {
            format!("{pack}+eng")
        } else {
            pack.to_owned()
        };
        let words = parse_tsv(&invoke(file.path(), &super::tsv_args(&language), 45).ok()?).ok()?;
        let score = mean(&words);
        if !(0.80..=1.0).contains(&score)
            || letters(&words).filter(|&c| supports(pack, c)).count() * 2 < letters(&words).count()
        {
            continue;
        }
        if choice.is_some() {
            return None;
        }
        choice = Some((pack, language, words));
    }
    choice
}

// Some nominations are different languages in one script, others are
// neighboring scripts. Require the caller to verify support for the actual
// letters before consulting the alternate.
pub(crate) fn alternative(pack: &str) -> Option<&'static str> {
    PACKS
        .iter()
        .find(|(_, names)| names.first() == Some(&pack))?
        .1
        .get(1)
        .copied()
}

pub(crate) fn joint(image: &DynamicImage, packs: [&str; 2]) -> Result<Option<Vec<OcrWord>>> {
    let pair = packs.join("+");
    if resolved_tesseract_language(&pair).is_err() {
        return Ok(None);
    }
    let language = if resolved_tesseract_language("eng").is_ok() {
        format!("{pair}+eng")
    } else {
        pair
    };
    let file = tempfile::Builder::new().suffix(".png").tempfile()?;
    image.save_with_format(file.path(), image::ImageFormat::Png)?;
    let words = parse_tsv(&invoke(file.path(), &super::tsv_args(&language), 45)?)?;
    Ok((mean(&words) >= 0.8).then_some(words))
}

// A specialist can mistake a word printed in a different script for a
// number. Check the original location, not just a bag of digits. Only
// restore a word when a single upright, confident Latin reading occupies
// the same space. Do not raise the score used to choose a specialist.
fn retain_number_slots(primary: &[OcrWord], proposed: &mut [OcrWord], pack: &str) -> Option<()> {
    // Even a single glyph can change a date, exponent, sign or amount.
    // Keep decimal marks, grouping, currency and boundary punctuation.
    fn protected(words: &[OcrWord], i: usize) -> bool {
        let word = &words[i];
        let text = word.text.trim();
        if text.contains(char::is_numeric)
            || text.contains(|c| {
                matches!(
                    c,
                    '$' | '£' | '¥' | '¢' | '৳' | '฿' | '\u{20a0}'..='\u{20c0}'
                )
            })
        {
            return true;
        }
        matches!(
            text,
            "+" | "-" | "−" | "(" | ")" | "%" | "‰" | "." | "," | "/" | ":"
        ) && [i.checked_sub(1), Some(i + 1)]
            .into_iter()
            .flatten()
            .filter_map(|j| words.get(j))
            .any(|near| near.line == word.line && near.text.contains(char::is_numeric))
    }

    let suffixes = affix::supported(primary, proposed, pack);
    let mut restore = Vec::new();
    let mut claimed = std::collections::BTreeSet::new();
    let mut budget = 1_000_000_usize;
    for j in 0..proposed.len() {
        if !protected(proposed, j) {
            continue;
        }
        let next = &proposed[j];
        budget = budget.checked_sub(primary.len())?;
        let mut matches = primary.iter().enumerate().filter(|(_, w)| {
            aligns(w, next) || (suffixes && affix::spans_pair(w, next, proposed.get(j + 1), pack))
        });
        let (i, old) = matches.next()?;
        if matches.next().is_some() || !claimed.insert(i) || old.turn != 0 || next.turn != 0 {
            return None;
        }
        // A second candidate (even a word) cannot share this printed
        // position. Check before copying a stronger reading into the slot.
        budget = budget.checked_sub(proposed.len())?;
        if proposed
            .iter()
            .enumerate()
            .any(|(k, other)| k != j && aligns(old, other))
        {
            return None;
        }
        if old.text.trim() == next.text.trim() || (suffixes && affix::same_value(old, next, pack)) {
            continue;
        }
        if !(0.95..=1.).contains(&old.score)
            || old.text.len() < 3
            || !old.text.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return None;
        }
        restore.push((i, j));
    }
    // The preflight multiset cannot prove this. A repeated amount may
    // have been counted where a name was subsequently restored.
    for (i, old) in primary.iter().enumerate() {
        if old.score >= 0.95 && protected(primary, i) && !claimed.contains(&i) {
            return None;
        }
    }
    // A later conflict must leave the specialist intact for the independent
    // position-only comparison.
    for (i, j) in restore {
        let next = &mut proposed[j];
        let line = next.line;
        next.clone_from(&primary[i]);
        next.line = line;
    }
    Some(())
}

fn aligns(word: &OcrWord, other: &OcrWord) -> bool {
    let a = word.ink.unwrap_or(word.rect);
    let b = other.ink.unwrap_or(other.rect);
    (0..2).all(|i| {
        let (u, v) = (a[i + 2], b[i + 2]);
        let extent = (a[i] + u).min(b[i] + v) - a[i].max(b[i]);
        u > 0. && v > 0. && extent >= 0.7 * u.max(v)
    })
}

mod affix;
mod agreement;

enum Reading {
    Page(Vec<OcrWord>),
    Positions(Vec<(usize, String)>),
}

pub(crate) fn refine(image: &DynamicImage, primary: &mut super::Observation) {
    match read(image, &primary.words) {
        // A different page detector cannot inherit the first reader's rejected regions.
        Some(Reading::Page(words)) => *primary = words.into(),
        Some(Reading::Positions(changes)) => {
            // Keep the original confidence, locations, review state and rejected strips.
            for (index, text) in changes {
                let w = &mut primary.words[index];
                w.text = text;
                w.reread = true;
            }
        }
        None => {}
    }
}

fn read(image: &DynamicImage, primary: &[OcrWord]) -> Option<Reading> {
    if !eligible(primary) {
        return None;
    }
    let file = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    image
        .save_with_format(file.path(), image::ImageFormat::Png)
        .ok()?;
    let osd = invoke(file.path(), &["stdout", "-l", "osd", "--psm", "0"], 15).ok()?;
    let mut best = None;
    let mut high = 0.;
    let mut positions = None;
    for &pack in candidates(&osd)? {
        if resolved_tesseract_language(pack).is_err() {
            continue;
        }
        let Ok(mut words) =
            invoke(file.path(), &super::tsv_args(pack), 45).and_then(|s| parse_tsv(&s))
        else {
            continue;
        };
        if let Some(score) = evidence(primary, &words, pack)
            && score > high
            && retain_number_slots(primary, &mut words, pack).is_some()
        {
            high = score;
            best = Some(words);
        } else if best.is_none()
            && positions.is_none()
            && agreement::eligible(primary, &words, pack)
        {
            positions = Some((pack, words));
        }
    }
    if let Some(words) = best {
        return Some(Reading::Page(words));
    }
    let (pack, words) = positions?;
    agreement::retry(image, primary, &words, pack).map(Reading::Positions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str, score: f32) -> Vec<OcrWord> {
        (0..12)
            .map(|line| OcrWord {
                text: text.to_owned(),
                rect: [10., 20. * line as f32, 120., 12.],
                line,
                score,
                ink: None,
                turn: 0,
                reread: false,
            })
            .collect()
    }

    #[test]
    fn detection_only_nominates_known_readers_on_upright_text() {
        assert_eq!(
            candidates("Rotate: 0\nScript: Kannada\n"),
            Some(&["kan", "sin"][..])
        );
        assert!(candidates("Rotate: 90\nScript: Kannada").is_none());
        assert!(candidates("Script: Kannada").is_none());
        assert!(candidates("Rotate: 0\nScript: arbitrary").is_none());
    }

    #[test]
    fn require_script_evidence_and_coverage_on_uncertain_readings() {
        let first = page("missing", 0.45);
        let good = page("বাংলাদেশ", 0.92);
        assert!(eligible(&first));
        assert!(!eligible(&good));
        assert!(!eligible(&first[..3]));
        assert!(evidence(&first, &good, "ben").is_some());
        assert!(evidence(&first, &good, "kan").is_none());
        let fragments = page("ল", 0.99)
            .into_iter()
            .cycle()
            .take(96)
            .collect::<Vec<_>>();
        assert!(evidence(&first, &fragments, "ben").is_none());
        assert!(evidence(&first, &page("বাংলাদেশ", 0.2), "ben").is_none());
        let mut cropped = good.clone();
        for w in &mut cropped {
            w.rect[1] *= 0.2;
        }
        assert!(evidence(&first, &cropped, "ben").is_none());
        let mut bill = first.clone();
        bill[1].text = "$152.60".into();
        bill[1].score = 0.99;
        assert!(evidence(&bill, &good, "ben").is_none());
        let mut alternative = good;
        alternative[1].text = "152.60".into();
        assert!(evidence(&bill, &alternative, "ben").is_some());
        bill[2] = bill[1].clone();
        assert!(evidence(&bill, &alternative, "ben").is_none());
    }
}
