use super::{Display, leftward::Mark, spacing::Cell};
use librarian_core::layout::{Rect, Word};
use pdfium_render::prelude::*;

const ALIKE: f32 = 0.8;
const TRACK: f32 = 0.45;
const PITCH: std::ops::RangeInclusive<f32> = 0.35..=1.9;
const LEAST: usize = 3;
const STEP: f32 = 3.0;

struct Glyph {
    text: char,
    index: usize,
    word: usize,
    size: f32,
    ink: Rect,
    after_space: bool,
}

struct Run {
    first: usize,
    last: usize,
}

fn full(c: char) -> bool {
    matches!(u32::from(c), 0x2E80..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

pub fn present(words: &[Word]) -> bool {
    let tall = words
        .iter()
        .filter(|w| w.text.chars().filter(|c| full(*c)).count() >= 2 && w.bbox.h > 1.4 * w.bbox.w);
    let stacked = words.windows(2).filter(|pair| {
        let (a, b) = (&pair[0], &pair[1]);
        let em = a.size.max(1.0);
        a.text.chars().all(full)
            && b.text.chars().all(full)
            && (a.bbox.cx() - b.bbox.cx()).abs() <= TRACK * em
            && PITCH.contains(&((b.bbox.cy() - a.bbox.cy()) / em))
    });
    tall.count() + stacked.count() >= LEAST
}

fn below(a: &Glyph, b: &Glyph) -> bool {
    let em = a.size.max(b.size).max(1.0);
    let (across, down) = (b.ink.cx() - a.ink.cx(), b.ink.cy() - a.ink.cy());
    let level = a.text.is_ascii_alphanumeric() && b.text.is_ascii_alphanumeric();
    a.size.min(b.size) >= ALIKE * em
        && ((across.abs() <= TRACK * em && PITCH.contains(&(down / em)))
            || (level && across > 0.0 && across <= 0.7 * em && down.abs() <= 0.15 * em)
            || (level && across.abs() <= 0.2 * em && (0.0..=1.2 * em).contains(&down)))
}

fn runs(glyphs: &[Glyph]) -> Vec<Run> {
    let mut found = Vec::new();
    let mut first = 0;
    for at in 1..=glyphs.len() {
        if at < glyphs.len() && below(&glyphs[at - 1], &glyphs[at]) {
            continue;
        }
        let own = &glyphs[first..at];
        let wide = own.iter().filter(|g| full(g.text)).count();
        let down = own
            .windows(2)
            .filter(|p| {
                full(p[0].text)
                    && full(p[1].text)
                    && p[1].ink.cy() - p[0].ink.cy() > 0.3 * p[0].size
            })
            .count();
        if own.len() >= LEAST && 2 * wide >= own.len() && down + 1 >= LEAST {
            found.push(Run {
                first,
                last: at - 1,
            });
        }
        first = at;
    }
    found
}

fn glyphs(
    marks: &[Mark],
    words: &[Word],
    chars: &PdfPageTextChars<'_>,
    display: &Display,
) -> Vec<Glyph> {
    let mut found: Vec<Glyph> = Vec::with_capacity(marks.len());
    let mut space = false;
    for mark in marks {
        if mark.text.is_whitespace() {
            space = true;
            continue;
        }
        let Some(word) = words.get(mark.word) else {
            continue;
        };
        let ink = chars.get(mark.index).ok().and_then(|c| {
            let bounds = c.tight_bounds().ok()?;
            let corners = [
                (bounds.left().value, bounds.bottom().value),
                (bounds.right().value, bounds.bottom().value),
                (bounds.right().value, bounds.top().value),
                (bounds.left().value, bounds.top().value),
            ];
            Some(display.rect(corners))
        });
        if let Some(ink) = ink.filter(Rect::finite) {
            found.push(Glyph {
                text: mark.text,
                index: mark.index,
                word: mark.word,
                size: word.size,
                ink,
                after_space: std::mem::take(&mut space),
            });
        }
    }
    found
}

pub fn rebuild(
    display: Display,
    chars: &PdfPageTextChars<'_>,
    marks: &[Mark],
    words: &mut Vec<Word>,
    cells: &mut Vec<Cell>,
) {
    let glyphs = glyphs(marks, words, chars, &display);
    let mut held = vec![0usize; words.len()];
    let mut whole = vec![0usize; words.len()];
    for glyph in &glyphs {
        whole[glyph.word] += 1;
    }
    let runs = runs(&glyphs);
    for glyph in runs.iter().flat_map(|run| &glyphs[run.first..=run.last]) {
        held[glyph.word] += 1;
    }
    let taken: Vec<bool> = held
        .iter()
        .zip(&whole)
        .zip(words.iter())
        .map(|((held, whole), word)| {
            *held > 0 && held == whole && !word.rotated && word.text.chars().count() == *whole
        })
        .collect();
    let mut line = words.iter().map(|word| word.line).max().unwrap_or(0);
    let mut fresh: Vec<(Word, Cell)> = Vec::new();
    for run in runs {
        line += 1;
        let mut open = false;
        let own = &glyphs[run.first..=run.last];
        let mut axis: Vec<f32> = own
            .iter()
            .filter(|g| full(g.text))
            .map(|g| g.ink.cx())
            .collect();
        axis.sort_by(f32::total_cmp);
        let axis = axis[axis.len() / 2];
        for (at, glyph) in own.iter().enumerate() {
            if !taken[glyph.word] {
                open = false;
                continue;
            }
            let source = &words[glyph.word];
            let split = glyph.after_space
                && at > 0
                && glyph.text.is_ascii_alphanumeric()
                && own[at - 1].text.is_ascii_alphanumeric();
            let half = 0.5 * glyph.size;
            let place = Rect::from_edges(
                (axis - half).min(glyph.ink.x),
                glyph.ink.y,
                (axis + half).max(glyph.ink.right()),
                glyph.ink.bottom(),
            );
            match fresh.last_mut().filter(|_| open && !split) {
                Some((word, cell)) => {
                    word.text.push(glyph.text);
                    word.bbox = word.bbox.union(&place);
                    cell.bounds = word.bbox;
                }
                None => {
                    let mut word = source.clone();
                    word.text = glyph.text.to_string();
                    word.bbox = place;
                    word.line = line;
                    word.rotated = true;
                    word.quarter_turns = 1;
                    word.hyphen = false;
                    word.superscript_start = None;
                    word.scripts = Vec::new();
                    let cell = Cell {
                        bounds: place,
                        first: glyph.index,
                    };
                    fresh.push((word, cell));
                    open = true;
                }
            }
        }
    }
    if fresh.is_empty() {
        return;
    }
    let mut kept = taken.iter();
    words.retain(|_| !kept.next().is_some_and(|taken| *taken));
    let mut kept = taken.iter();
    cells.retain(|_| !kept.next().is_some_and(|taken| *taken));
    let rightward = |a: &(Word, Cell), b: &(Word, Cell)| {
        let step = b.0.bbox.cx() - a.0.bbox.cx();
        a.0.bbox.overlap_y(&b.0.bbox) > 0.0 && step > 0.0 && step <= STEP * a.0.size.max(1.0)
    };
    for group in fresh.chunk_by_mut(rightward) {
        group.reverse();
    }
    for (word, cell) in fresh {
        words.push(word);
        cells.push(cell);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(text: &str, x: f32, top: f32) -> Vec<Glyph> {
        let place = |(at, text)| Glyph {
            text,
            index: at,
            word: at,
            size: 10.0,
            ink: Rect::new(x - 4.0, top + 11.0 * at as f32, 8.0, 9.0),
            after_space: false,
        };
        text.chars().enumerate().map(place).collect()
    }

    #[test]
    fn columns_end_where_the_pen_returns_to_the_top() {
        let mut glyphs = column("私には妹がいます", 200.0, 50.0);
        glyphs.extend(column("まだ三才の頃", 184.0, 50.0));
        let mut level = column("横書きの文", 100.0, 300.0);
        for (at, glyph) in level.iter_mut().enumerate() {
            glyph.ink = Rect::new(100.0 + 10.0 * at as f32, 300.0, 9.0, 9.0);
        }
        glyphs.extend(level);
        let found: Vec<_> = runs(&glyphs).iter().map(|r| (r.first, r.last)).collect();
        assert_eq!(found, [(0, 7), (8, 13)]);
    }
}
