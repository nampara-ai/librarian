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

pub fn mark_words(page: &mut PageInput, tints: &[Rect], notes: &[(Rect, Marks)]) {
    let mut marks = vec![Marks::default(); page.words.len()];
    for rule in page.rules.iter().filter(|r| r.h <= 1.5 && r.w >= 3.0) {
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
        for index in hugged(page, rule, |w, s| place(w, s) == 1) {
            marks[index].underline = true;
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
