use super::geom::merge_intervals;
use super::text::{word_baseline as baseline, word_size};
use super::{Marks, Origin, PageInput, Rect, Word};

const SLACK: f32 = 0.7;

fn marked(word: &Word) -> bool {
    (!word.hidden || word.origin == Origin::OcrLayer)
        && !word.rotated
        && word.excluded.is_none()
        && word.bbox.finite()
        && !word.text.chars().all(|c| matches!(c, '☐' | '☑' | '☒'))
}

fn hugged(page: &PageInput, line: &Rect, held: impl Fn(&Word, f32) -> bool) -> Vec<usize> {
    let mut found: Vec<usize> = (0..page.words.len())
        .filter(|index| {
            let word = &page.words[*index];
            let size = word_size(word).max(1.0);
            marked(word)
                && word.bbox.overlap_x(line) > 0.6 * word.bbox.w.max(0.1)
                && held(word, size)
        })
        .collect();
    found.sort_by(|a, b| page.words[*a].bbox.x.total_cmp(&page.words[*b].bbox.x));
    let (Some(first), Some(last)) = (found.first(), found.last()) else {
        return Vec::new();
    };
    let size = word_size(&page.words[*first]).max(1.0);
    let ends = page.words[*first].bbox.x - line.x <= SLACK * size
        && line.right() - page.words[*last].bbox.right() <= SLACK * size;
    let spans = found
        .iter()
        .map(|i| (page.words[*i].bbox.x, page.words[*i].bbox.right()))
        .collect();
    let covered: f32 = merge_intervals(spans, size)
        .iter()
        .map(|(a, b)| b - a)
        .sum();
    if ends && covered >= 0.8 * line.w {
        found
    } else {
        Vec::new()
    }
}

fn is_fraction_bar_for_marks(page: &PageInput, rule: &Rect, above: &[usize]) -> bool {
    let Some(&first) = above.first() else {
        return false;
    };
    let size = word_size(&page.words[first]).max(1.0);
    // Genuine underlined prose phrases ("Payment Terms.", "Summary of Charges")
    // have multiple alphabetic words (or end in sentence punctuation) and are
    // never fraction numerators.
    let prose_above = above
        .iter()
        .filter(|&&i| {
            let core = page.words[i]
                .text
                .trim_matches(|c: char| !c.is_alphabetic());
            core.chars().count() >= 4 && core.chars().all(|c| c.is_ascii_alphabetic())
        })
        .count();
    if prose_above >= 2 {
        return false;
    }
    let slack = (0.45 * size).min(0.45 * rule.w + 1.5);
    let below: Vec<&Word> = page
        .words
        .iter()
        .filter(|w| {
            marked(w)
                && w.bbox.cy() > rule.cy()
                && w.bbox.y - rule.cy() <= 0.85 * size
                && w.bbox.overlap_x(rule) > 0.5 * w.bbox.w.max(0.1)
        })
        .collect();
    if below.is_empty() {
        return false;
    }
    let prose_below = below
        .iter()
        .filter(|w| {
            let core = w.text.trim_matches(|c: char| !c.is_alphabetic());
            core.chars().count() >= 4 && core.chars().all(|c| c.is_ascii_alphabetic())
        })
        .count();
    if prose_below >= 2 {
        return false;
    }
    let den_left = below.iter().map(|w| w.bbox.x).fold(f32::MAX, f32::min);
    let den_right = below
        .iter()
        .map(|w| w.bbox.right())
        .fold(f32::MIN, f32::max);
    if den_left < rule.x - slack || den_right > rule.right() + slack {
        return false;
    }
    // An underline above a regular prose line has prose continuing on that lower
    // baseline well beyond the rule's horizontal extent.
    let den_base = baseline(below[0]);
    let prose_outside = page
        .words
        .iter()
        .filter(|w| {
            marked(w)
                && (baseline(w) - den_base).abs() <= 0.25 * size
                && (w.bbox.right() < rule.x - slack || w.bbox.x > rule.right() + slack)
                && w.text.chars().filter(|c| c.is_alphabetic()).count() >= 3
        })
        .count();
    prose_outside < 2
}

pub fn mark_words(page: &mut PageInput, tints: &[Rect], notes: &[(Rect, Marks)]) {
    let mut marks = vec![Marks::default(); page.words.len()];
    for rule in page.rules.iter().filter(|r| r.h <= 1.8 && r.w >= 3.0) {
        let place = |word: &Word, size: f32| {
            let drop = (rule.cy() - baseline(word)) / size;
            let slack = if word.origin == Origin::Native {
                0.0
            } else {
                0.06
            };
            if (-0.08 - slack..=0.34 + slack).contains(&drop) {
                1
            } else if (-0.5..=-0.14 - slack).contains(&drop) {
                2
            } else {
                0
            }
        };
        let under = hugged(page, rule, |w, s| place(w, s) == 1);
        let divides = is_fraction_bar_for_marks(page, rule, &under)
            && super::math::level_sign(page, rule, &page.rules);
        if !divides {
            for index in under {
                marks[index].underline = true;
            }
        }
        for index in hugged(page, rule, |w, s| place(w, s) == 2) {
            marks[index].strikeout = true;
        }
    }
    for tint in tints {
        let fits = |word: &Word, size: f32| {
            tint.contains_center(&word.bbox) && (0.6..=2.0).contains(&(tint.h / size))
        };
        for index in hugged(page, tint, fits) {
            marks[index].highlight = true;
        }
    }
    for (area, kind) in notes {
        for (word, found) in page.words.iter().zip(&mut marks) {
            if marked(word)
                && area.contains_center(&word.bbox)
                && word.bbox.overlap_x(area) > 0.6 * word.bbox.w
            {
                found.underline |= kind.underline;
                found.strikeout |= kind.strikeout;
                found.highlight |= kind.highlight;
            }
        }
    }
    for (word, found) in page.words.iter_mut().zip(marks) {
        word.marks.underline |= found.underline;
        word.marks.strikeout |= found.strikeout;
        word.marks.highlight |= found.highlight;
    }
}
