use super::ReadRaster;
use anyhow::Result;
use image::{DynamicImage, GenericImage, RgbImage};
use librarian_core::layout::{DocumentInput, PageInput, Rect, Word};
use std::collections::BTreeMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const SAMPLES: usize = 8;
const REACH: usize = 48;

#[derive(Default, Clone, Copy)]
struct Look {
    words: usize,
    odd: usize,
    letters: usize,
    vowels: usize,
}

fn intricate(c: char) -> bool {
    matches!(u32::from(c), 0x0590..=0x08FF | 0x0900..=0x109F | 0x1780..=0x17FF)
}

fn odd(text: &str) -> bool {
    let chars: Vec<char> = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .chars()
        .collect();
    let letters = chars.iter().filter(|c| c.is_alphabetic()).count();
    let latin = chars.iter().filter(|c| c.is_ascii_alphabetic()).count();
    let accented = chars
        .iter()
        .filter(|c| matches!(u32::from(**c), 0x00C0..=0x024F))
        .count();
    let inner = chars.windows(3).any(|w| {
        w[0].is_alphabetic()
            && w[2].is_alphabetic()
            && !w[1].is_alphabetic()
            && !is_combining_mark(w[1])
            && !"'’‘-‐‑‒–—./_@&·:,()\u{ad}\u{200b}\u{200c}\u{200d}".contains(w[1])
    });
    let climbs = chars
        .windows(2)
        .filter(|w| w[0].is_lowercase() && w[1].is_uppercase())
        .count();
    inner
        || climbs >= 2
        || text.chars().any(super::decoding::lost)
        || chars.iter().any(|c| intricate(*c))
        || (accented >= 3 && accented * 5 >= letters * 3)
        || (latin >= 4
            && latin == letters
            && chars.iter().any(|c| c.is_lowercase())
            && !chars
                .iter()
                .any(|c| "aeiouy".contains(c.to_ascii_lowercase())))
}

fn sound(word: &Word) -> bool {
    word.excluded.is_none()
        && !word.hidden
        && !word.rotated
        && word.bbox.finite()
        && word.bbox.w > 1.0
        && word.bbox.h > 1.0
}

impl Look {
    fn add(&mut self, text: &str) {
        for c in text.chars().filter(char::is_ascii_alphabetic) {
            self.letters += 1;
            self.vowels += usize::from("aeiouy".contains(c.to_ascii_lowercase()));
        }
        if text.chars().count() >= 3 && !super::decoding::address(text) {
            self.words += 1;
            self.odd += usize::from(odd(text));
        }
    }

    fn strange(self) -> bool {
        (self.odd >= 2 && self.odd * 10 >= self.words)
            || (self.letters >= 60
                && (self.vowels * 100 < self.letters * 24 || self.vowels * 100 > self.letters * 62))
    }
}

/// What a reading of the page says about the text of the file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Sound,
    Wrong,
    Open,
}

struct Sample {
    bbox: Rect,
    text: String,
}

fn samples(page: &PageInput, font: u32) -> Vec<Sample> {
    let mut runs: Vec<(u32, Sample)> = Vec::new();
    for word in &page.words {
        if word.font != font || !sound(word) {
            continue;
        }
        match runs.last_mut() {
            Some((line, run))
                if *line == word.line
                    && word.bbox.x >= run.bbox.x
                    && word.bbox.x - run.bbox.right() <= 2.0 * word.bbox.h
                    && run.text.chars().count() < REACH =>
            {
                run.bbox = run.bbox.union(&word.bbox);
                run.text.push_str(&word.text);
            }
            _ => runs.push((
                word.line,
                Sample {
                    bbox: word.bbox,
                    text: word.text.clone(),
                },
            )),
        }
    }
    let mut runs: Vec<Sample> = runs
        .into_iter()
        .map(|(_, run)| run)
        .filter(|run| run.text.chars().count() >= 4)
        .collect();
    runs.sort_by_key(|run| std::cmp::Reverse(run.text.chars().count()));
    runs.truncate(SAMPLES);
    runs
}

fn essence(text: &str) -> Vec<char> {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .collect()
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let kept = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = kept.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

fn alphabet(text: &[char]) -> Option<u32> {
    let mut blocks: BTreeMap<u32, usize> = BTreeMap::new();
    for c in text.iter().filter(|c| c.is_alphabetic()) {
        *blocks.entry(u32::from(*c) >> 7).or_default() += 1;
    }
    let total: usize = blocks.values().sum();
    blocks
        .into_iter()
        .find(|(_, count)| count * 5 >= total * 3)
        .map(|(block, _)| block)
}

fn sheet(image: &DynamicImage, page: &PageInput, samples: &[Sample]) -> (RgbImage, Vec<u32>) {
    let cuts: Vec<RgbImage> = samples
        .iter()
        .filter_map(|sample| {
            let around = Rect::new(
                sample.bbox.x - 0.3 * sample.bbox.h,
                sample.bbox.y - 0.1 * sample.bbox.h,
                sample.bbox.w + 0.6 * sample.bbox.h,
                1.2 * sample.bbox.h,
            );
            super::raster::cut(image, around, page.width, page.height).map(|cut| cut.to_rgb8())
        })
        .collect();
    let gap = 24;
    let width = cuts.iter().map(RgbImage::width).max().unwrap_or(0) + 2 * gap;
    let height = cuts.iter().map(|cut| cut.height() + gap).sum::<u32>() + gap;
    let mut canvas = RgbImage::from_pixel(width, height, image::Rgb([255; 3]));
    let mut ends = Vec::with_capacity(cuts.len());
    let mut y = gap;
    for cut in &cuts {
        let _ = canvas.copy_from(cut, gap, y);
        y += cut.height() + gap;
        ends.push(y - gap / 2);
    }
    (canvas, ends)
}

fn refuted(
    page: &PageInput,
    image: &DynamicImage,
    samples: &[Sample],
    reader: &mut (impl ReadRaster + ?Sized),
) -> Result<Verdict> {
    let (canvas, ends) = sheet(image, page, samples);
    if ends.len() != samples.len() {
        return Ok(Verdict::Open);
    }
    let words = reader.glance(&DynamicImage::ImageRgb8(canvas))?;
    let (mut wrong, mut total, mut trust, mut read) = (0, 0, 0.0, 0);
    let mut above = 0;
    for (sample, end) in samples.iter().zip(ends) {
        let mut seen = String::new();
        for word in &words {
            let middle = word.rect[1] + word.rect[3] / 2.0;
            if middle >= above as f32 && middle < end as f32 {
                let count = word.text.chars().count();
                seen.push_str(&word.text);
                trust += word.score * count as f32;
                read += count;
            }
        }
        above = end;
        let (claimed, seen) = (essence(&sample.text), essence(&seen));
        let foreign = |own: u32| own >= 8 && Some(own) != alphabet(&seen);
        if seen.is_empty() || alphabet(&claimed).is_some_and(foreign) {
            continue;
        }
        wrong += distance(&claimed, &seen);
        total += claimed.len().max(seen.len());
    }
    if read < 12 || total == 0 {
        return Ok(Verdict::Open);
    }
    let trust = trust / read as f32;
    let agreed = 1.0 - wrong as f32 / total as f32;
    Ok(
        if (agreed < 0.5 && trust >= 0.55) || (agreed < 0.8 && trust >= 0.8) {
            Verdict::Wrong
        } else if agreed >= 0.8 {
            Verdict::Sound
        } else {
            Verdict::Open
        },
    )
}

pub fn suspects(input: &DocumentInput, settled: &[bool], foreign: &[bool]) -> Vec<(u32, usize)> {
    let mut looks = vec![Look::default(); input.fonts.len()];
    let mut most = vec![(0usize, 0usize); input.fonts.len()];
    for (index, page) in input.pages.iter().enumerate() {
        let mut here = vec![0usize; input.fonts.len()];
        for word in page.words.iter().filter(|word| sound(word)) {
            let font = word.font as usize;
            if font < looks.len() {
                looks[font].add(&word.text);
                here[font] += word.text.chars().count();
            }
        }
        for (font, count) in here.into_iter().enumerate() {
            if count > most[font].0 {
                most[font] = (count, index);
            }
        }
    }
    looks
        .iter()
        .enumerate()
        .filter(|(font, look)| {
            let told = |list: &[bool]| list.get(*font).copied().unwrap_or(false);
            !told(settled) && (look.strange() || told(foreign))
        })
        .map(|(font, _)| (font as u32, most[font].1))
        .collect()
}

pub fn judge(
    page: &PageInput,
    font: u32,
    image: &DynamicImage,
    reader: &mut (impl ReadRaster + ?Sized),
) -> Result<Verdict> {
    let samples = samples(page, font);
    if samples
        .iter()
        .map(|s| s.text.chars().count())
        .sum::<usize>()
        < 12
    {
        return Ok(Verdict::Open);
    }
    refuted(page, image, &samples, reader)
}
