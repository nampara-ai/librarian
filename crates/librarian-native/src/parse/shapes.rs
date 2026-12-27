use crate::ocr::OcrWord;
use librarian_core::layout::{PageInput, Rect};
use std::collections::BTreeSet;

const LETTERS: usize = 4;

fn typed(page: &PageInput) -> Vec<Rect> {
    page.words
        .iter()
        .filter(|word| !word.hidden && word.excluded.is_none())
        .map(|word| word.bbox)
        .collect()
}

fn letters(page: &PageInput) -> Vec<Rect> {
    let typed = typed(page);
    let sheet = Rect::new(0.0, 0.0, page.width, page.height);
    let mut found: Vec<Rect> = page
        .drawings
        .iter()
        .filter(|shape| {
            shape.finite()
                && (0.004..=0.08).contains(&(shape.h / page.height))
                && (0.08..=2.5).contains(&(shape.w / shape.h))
                && sheet.contains_center(shape)
        })
        .filter(|shape| !typed.iter().any(|word| word.contains_center(shape)))
        .copied()
        .collect();
    found.sort_by(|a, b| a.y.total_cmp(&b.y));
    found
}

fn root(parents: &mut [usize], mut at: usize) -> usize {
    while parents[at] != at {
        parents[at] = parents[parents[at]];
        at = parents[at];
    }
    at
}

fn beside(a: &Rect, b: &Rect) -> bool {
    let (low, high) = (a.h.min(b.h), a.h.max(b.h));
    high <= 2.5 * low
        && a.overlap_y(b) >= 0.5 * low
        && a.x.max(b.x) - a.right().min(b.right()) <= 1.2 * high
}

pub fn worded(line: &[&OcrWord]) -> bool {
    let glyphs = || {
        let all = line.iter().flat_map(|word| word.text.chars());
        all.filter(|c| c.is_alphanumeric())
    };
    let (count, letters) = (glyphs().count(), glyphs().collect::<BTreeSet<char>>());
    let trust = line.iter().map(|word| word.score).sum::<f32>() / line.len().max(1) as f32;
    let short = 12usize.saturating_sub(letters.len()) as f32 / 12.0;
    letters.len() >= 2 && 3 * letters.len() >= count.min(24) && trust >= 0.45 + 0.4 * short
}

pub fn certain(line: &[&OcrWord]) -> bool {
    let glyphs = line.iter().flat_map(|word| word.text.chars());
    let letters: BTreeSet<char> = glyphs.filter(|c| c.is_alphanumeric()).collect();
    let trust = line.iter().map(|word| word.score).fold(1.0, f32::min);
    worded(line) && (letters.len() >= 4 || (letters.len() == 3 && trust >= 0.95))
}

fn join(regions: &mut Vec<Rect>, mut region: Rect) {
    while let Some(at) = regions
        .iter()
        .position(|other| other.intersection_area(&region) > 0.0)
    {
        region = region.union(&regions.swap_remove(at));
    }
    regions.push(region);
}

pub fn lettering(page: &PageInput) -> Vec<Rect> {
    let shapes = letters(page);
    let typed = typed(page);
    let sheet = Rect::new(0.0, 0.0, page.width, page.height);
    let lines = page.outlined.iter().filter(|line| {
        line.finite()
            && (0.006..=0.2).contains(&(line.h / page.height))
            && sheet.contains_center(line)
            && !typed.iter().any(|word| line.contains_center(word))
    });
    let mut regions: Vec<Rect> = Vec::new();
    for line in lines {
        join(&mut regions, line.grow(0.3 * line.h));
    }
    let mut parents: Vec<usize> = (0..shapes.len()).collect();
    for (at, shape) in shapes.iter().enumerate() {
        for (next, other) in shapes.iter().enumerate().skip(at + 1) {
            if other.y > shape.bottom() {
                break;
            }
            if beside(shape, other) {
                let (a, b) = (root(&mut parents, at), root(&mut parents, next));
                parents[b] = a;
            }
        }
    }
    let mut lines: Vec<(usize, Rect, f32)> = vec![(0, Rect::default(), 0.0); shapes.len()];
    for (at, shape) in shapes.iter().enumerate() {
        let line = &mut lines[root(&mut parents, at)];
        line.1 = if line.0 == 0 {
            *shape
        } else {
            line.1.union(shape)
        };
        line.0 += 1;
        line.2 = line.2.max(shape.h);
    }
    for (count, line, tallest) in lines {
        if count < LETTERS || line.w < 2.5 * tallest || line.h > 2.0 * tallest {
            continue;
        }
        join(&mut regions, line.grow(tallest));
    }
    let area: f32 = regions.iter().map(Rect::area).sum();
    if regions.len() > 6 || area > 0.4 * page.width * page.height {
        return vec![Rect::new(0.0, 0.0, page.width, page.height)];
    }
    regions
}
