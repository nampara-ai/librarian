//! Letters that are drawn on the page and missing in its text layer. Word gives some
//! letters of a formula a second text that PDFium cannot use, and then they have none.

use super::spacing::Cell;
use librarian_core::layout::{Exclusion, Font, Marks, Origin, Rect, ScriptRun, Word};

pub(super) struct Letter {
    pub text: char,
    pub bbox: Rect,
    pub baseline: f32,
    pub size: f32,
    pub font: String,
    /// A box lies over it. It is kept with the words that a box hides.
    pub covered: bool,
}

/// The side on which a part of this size and baseline is a mark: true under the line.
fn side(size: f32, baseline: f32, part: (f32, f32)) -> Option<bool> {
    let rise = (baseline - part.1) / size.max(1.0);
    let most = if rise.abs() >= 0.15 { 0.9 } else { 0.82 };
    let mark = (0.15..=0.75).contains(&rise) || (-0.5..=-0.06).contains(&rise);
    (mark && part.0 <= most * size).then_some(rise < 0.0)
}

fn add(scripts: &mut Vec<ScriptRun>, run: ScriptRun) {
    match scripts.last_mut() {
        Some(last)
            if last.end == run.start && (last.lowered, last.inner) == (run.lowered, run.inner) =>
        {
            last.end = run.end;
        }
        _ => scripts.push(run),
    }
}

/// Append a word that follows without a gap.
fn join(word: &mut Word, next: Word) {
    let offset = word.text.len() as u32;
    let end = offset + next.text.len() as u32;
    let own = side(word.size, word.baseline, (next.size, next.baseline));
    let before = side(next.size, next.baseline, (word.size, word.baseline));
    let run = |start, end, lowered, inner| ScriptRun {
        start,
        end,
        lowered,
        inner,
        behind: false,
    };
    let clear = next.bbox.x >= word.bbox.right() - 0.06 * word.size;
    let last = word.scripts.last().filter(|run| run.end == offset);
    let turned = last.filter(|_| clear).map(|run| !run.lowered);
    if let Some(lowered) = before {
        // The first part is a mark of the second.
        word.scripts = vec![run(0, offset, lowered, None)];
        (word.size, word.baseline) = (next.size, next.baseline);
    }
    if let Some(lowered) = own {
        let mut from = offset;
        for inner in &next.scripts {
            add(
                &mut word.scripts,
                run(from, offset + inner.start, lowered, None),
            );
            let (start, end) = (offset + inner.start, offset + inner.end);
            add(
                &mut word.scripts,
                run(start, end, lowered, Some(!inner.lowered)),
            );
            from = end;
        }
        add(&mut word.scripts, run(from, end, lowered, None));
        word.scripts.retain(|run| run.start < run.end);
        if turned == Some(lowered)
            && let Some(run) = word.scripts.iter_mut().find(|run| run.start == offset)
        {
            run.behind = true;
        }
    } else {
        for part in next.scripts {
            let (start, end) = (offset + part.start, offset + part.end);
            let behind = part.behind;
            let part = run(start, end, part.lowered, part.inner);
            add(&mut word.scripts, ScriptRun { behind, ..part });
        }
    }
    word.text.push_str(&next.text);
    word.bbox = word.bbox.union(&next.bbox);
    word.hyphen = next.hyphen;
}

/// Whether a part begins where a word ends, on its line or as a mark of it.
fn follows(word: &Word, next: &Word) -> bool {
    let size = word.size.max(next.size);
    let gap = (next.bbox.x - word.bbox.right()) / size;
    !word.rotated
        && word.excluded.is_some() == next.excluded.is_some()
        && !word.hidden
        && (-0.2..=0.15).contains(&gap)
        && (word.baseline - next.baseline).abs() <= 0.75 * size
}

/// Put the letters where they are drawn: behind the word that ends there, or between
/// the words of their line.
pub(super) fn restore(
    letters: Vec<Letter>,
    fonts: &[Font],
    words: &mut Vec<Word>,
    cells: &mut Vec<Cell>,
) {
    let mut pieces: Vec<Word> = Vec::new();
    for letter in letters {
        let named = fonts.iter().position(|font| font.name == letter.font);
        let word = Word {
            text: letter.text.to_string(),
            bbox: letter.bbox,
            font: named.unwrap_or(0) as u32,
            size: letter.size,
            baseline: letter.baseline,
            origin: Origin::Native,
            confidence: 1.0,
            marks: Marks::default(),
            excluded: letter.covered.then_some(Exclusion::Covered),
            ..Word::default()
        };
        let level = |last: &&mut Word| {
            (last.size - word.size).abs() <= 0.06 * word.size
                && (last.baseline - word.baseline).abs() <= 0.05 * word.size
                && follows(last, &word)
        };
        match pieces.last_mut().filter(level) {
            Some(last) => join(last, word),
            None => pieces.push(word),
        }
    }
    for mut piece in pieces {
        let gap = |word: &Word| (piece.bbox.x - word.bbox.right()).abs();
        let close = |at: &usize| follows(&words[*at], &piece);
        let before = (0..words.len()).filter(close);
        let before = before.min_by(|a, b| gap(&words[*a]).total_cmp(&gap(&words[*b])));
        let at = before.unwrap_or_else(|| {
            let left = |at: &usize| {
                let word = &words[*at];
                (word.baseline - piece.baseline).abs() <= 0.5 * piece.size.max(word.size)
                    && word.bbox.cx() < piece.bbox.x
            };
            let last = (0..words.len()).filter(left);
            let last = last.max_by(|a, b| words[*a].bbox.x.total_cmp(&words[*b].bbox.x));
            let place = last.map_or(words.len(), |at| at + 1);
            let near = place.checked_sub(1);
            piece.line = near.map_or(0, |at| words[at].line);
            piece.ink = near.and_then(|at| words[at].ink);
            let first = near.map_or(0, |at| cells[at].first);
            let cell = Cell {
                bounds: piece.bbox,
                first,
            };
            words.insert(place, std::mem::take(&mut piece));
            cells.insert(place, cell);
            place
        });
        if !piece.text.is_empty() {
            join(&mut words[at], piece);
        }
        let next = words.get(at + 1);
        if next.is_some_and(|next| follows(&words[at], next)) {
            let next = words.remove(at + 1);
            cells.remove(at + 1);
            join(&mut words[at], next);
        }
        cells[at].bounds = cells[at].bounds.union(&words[at].bbox);
    }
}

#[test]
fn lost_marks_return_to_their_letter() {
    let word = |text: &str, x: f32, w: f32, size: f32, baseline: f32| Word {
        text: text.into(),
        bbox: Rect::new(x, baseline - 0.7 * size, w, 0.7 * size),
        size,
        baseline,
        ..Word::default()
    };
    let mut first = word("P𝑖", 10.0, 8.0, 11.0, 100.0);
    first.scripts = vec![ScriptRun {
        start: 1,
        end: 5,
        lowered: true,
        inner: None,
        behind: false,
    }];
    let mut words = vec![
        first,
        word(")", 24.0, 3.0, 11.0, 100.0),
        word("=", 40.0, 6.0, 11.0, 100.0),
    ];
    let cell = |word: &Word| Cell {
        bounds: word.bbox,
        first: 0,
    };
    let mut cells: Vec<Cell> = words.iter().map(cell).collect();
    let letter = |text, x| Letter {
        text,
        bbox: Rect::new(x, 97.0, 2.5, 5.0),
        baseline: 102.2,
        size: 8.0,
        font: String::new(),
        covered: false,
    };
    let under = |letter| Letter {
        covered: true,
        ..letter
    };
    let letters = vec![
        letter('𝑗', 18.2),
        letter('𝑘', 21.0),
        under(letter('y', 46.2)),
        letter('x', 70.0),
    ];
    restore(letters, &[], &mut words, &mut cells);
    let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    assert_eq!(texts, ["P𝑖𝑗𝑘)", "=", "y", "x"]);
    // A letter under a box joins no word that can be seen.
    let hidden: Vec<bool> = words.iter().map(|word| word.excluded.is_some()).collect();
    assert_eq!(hidden, [false, false, true, false]);
    assert_eq!(cells.len(), 4);
    let runs = &words[0].scripts;
    assert_eq!(
        (runs.len(), runs[0].start, runs[0].end, runs[0].lowered),
        (1, 1, 13, true)
    );
}
