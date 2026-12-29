use librarian_core::layout::{Rect, Word};
use std::collections::BTreeMap;
use std::ops::Range;

const REACH: f32 = 1.2;
const LOOSEST: f32 = 0.6;

pub struct Cell {
    pub bounds: Rect,
    pub first: usize,
}

#[derive(Clone, Copy)]
struct Link {
    left: usize,
    gap: f32,
    typed: bool,
    firm: bool,
    separate: bool,
}

fn along(word: &Word, bounds: &Rect) -> Option<(f32, f32)> {
    match (word.rotated, word.quarter_turns) {
        (false, _) => Some((bounds.x, bounds.right())),
        (true, 1) => Some((bounds.y, bounds.bottom())),
        (true, 2) => Some((-bounds.right(), -bounds.x)),
        (true, 3) => Some((-bounds.bottom(), -bounds.y)),
        _ => None,
    }
}

fn level(a: &Word, b: &Word) -> bool {
    if a.rotated {
        let (one, two) = if a.quarter_turns % 2 == 1 {
            (a.bbox.overlap_x(&b.bbox), a.bbox.w.min(b.bbox.w))
        } else {
            (a.bbox.overlap_y(&b.bbox), a.bbox.h.min(b.bbox.h))
        };
        return one > 0.0 || two <= 0.0;
    }
    (a.baseline - b.baseline).abs() <= 0.08 * a.size.max(b.size)
}

fn gap(words: &[Word], cells: &[Cell], left: usize) -> Option<f32> {
    let (a, b) = (&words[left], words.get(left + 1)?);
    let size = a.size.max(b.size).max(1.0);
    let joined = a.line == b.line
        && a.rotated == b.rotated
        && a.quarter_turns == b.quarter_turns
        && a.hidden == b.hidden
        && a.excluded.is_none()
        && b.excluded.is_none()
        && a.size.min(b.size) >= 0.6 * size
        && level(a, b);
    let end = along(a, &cells[left].bounds)?.1;
    let start = along(b, &cells[left + 1].bounds)?.0;
    let gap = (start - end) / size;
    (joined && (-0.3..=REACH).contains(&gap)).then_some(gap)
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphabetic()).count()
}

fn dense(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{a4cf}' | '\u{ac00}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..)
}

fn firm(left: &str, right: &str) -> bool {
    let sign = |text: &str| {
        text.chars()
            .all(|c| "=+<>±×÷·∈∪∩~|".contains(c) || matches!(c, '←'..='⇿' | '≈'..='⋿'))
    };
    let closed = left.ends_with([',', ';', ':', '.', '!', '?', ')', ']']);
    (closed && right.starts_with(|c: char| c.is_alphabetic() || "([".contains(c)))
        || sign(left)
        || sign(right)
        || left.contains(dense)
        || right.contains(dense)
}

// A tracked heading elsewhere on the sheet cannot justify collapsing a
// full word space between two substantial runs of text. Compare the gap
// with the actual advances on both sides, even for condensed faces.
fn separated(words: &[Word], cells: &[Cell], left: usize) -> Option<bool> {
    let (a, b) = (&words[left], &words[left + 1]);
    let (x0, x1) = along(a, &cells[left].bounds)?;
    let (y0, y1) = along(b, &cells[left + 1].bounds)?;
    let (la, lb) = (letters(&a.text), letters(&b.text));
    if la < 2 || lb < 2 {
        return Some(false);
    }
    let wider = ((x1 - x0) / la as f32).max((y1 - y0) / lb as f32);
    Some((y0 - x1) * 2.0 >= wider)
}

fn alone(text: &str) -> bool {
    letters(text) == 1
        && text.chars().filter(|c| c.is_alphanumeric()).count() == 1
        && !text.contains(dense)
        && !matches!(text, "a" | "A" | "I" | "&" | "y" | "e" | "o" | "à")
}

#[derive(Default)]
struct Look {
    tokens: usize,
    alone: usize,
    letters: usize,
    longest: usize,
}

impl Look {
    fn add(&mut self, text: &str) {
        let count = letters(text);
        if count > 0 {
            self.tokens += 1;
            self.alone += usize::from(alone(text));
            self.letters += count;
            self.longest = self.longest.max(count);
        }
    }

    fn broken(&self, least: usize, share: f32) -> bool {
        self.tokens >= least && self.alone as f32 >= share * self.tokens as f32
    }

    fn sound(&self) -> bool {
        self.tokens > 0
            && self.alone * 5 <= self.tokens
            && self.letters >= 3 * self.tokens
            && self.longest <= 24
    }
}

fn valley(gaps: &mut [f32]) -> Option<f32> {
    gaps.sort_by(f32::total_cmp);
    let spare = gaps.len() / 40;
    (0..gaps.len())
        .filter_map(|low| {
            let high = low + 1 + spare;
            let (a, b) = (gaps[low], *gaps.get(high)?);
            let wide = b - a >= 0.12 && b >= 1.5 * a.max(0.1) && a <= LOOSEST;
            (wide && (low + 1) * 5 >= gaps.len()).then_some((b - a, 0.5 * (a + b)))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|found| found.1)
}

fn limit(links: &[Link], single: bool) -> Option<f32> {
    let mut open: Vec<f32> = links
        .iter()
        .filter(|l| !l.typed && !l.firm)
        .map(|l| l.gap)
        .collect();
    if open.is_empty() {
        return None;
    }
    if let Some(found) = valley(&mut open) {
        return Some(found);
    }
    let (least, most) = (open[0], open[open.len() - 1]);
    let typed = links.iter().filter(|l| l.typed).count();
    let even = most <= LOOSEST && most - least <= 0.15;
    (even && (typed * 8 >= links.len() || single)).then_some(most + 0.01)
}

fn rejoined(words: &[Word], spans: &[Range<usize>], join: &impl Fn(usize) -> bool) -> Look {
    let mut look = Look::default();
    for span in spans {
        let mut text = String::new();
        for at in span.clone() {
            text.push_str(&words[at].text);
            if at + 1 == span.end || !join(at) {
                look.add(&text);
                text.clear();
            }
        }
    }
    look
}

struct Doubt {
    least: usize,
    share: f32,
    known: Option<f32>,
}

fn settle(
    words: &[Word],
    spans: &[Range<usize>],
    links: &[Link],
    doubt: &Doubt,
    joins: &mut [bool],
) -> Option<f32> {
    let mut before = Look::default();
    for at in spans.iter().cloned().flatten() {
        before.add(&words[at].text);
    }
    if !before.broken(doubt.least, doubt.share) {
        return None;
    }
    let single =
        spans.len() == 1 && before.alone == words[spans[0].clone()].len() && before.alone >= 5;
    let limit = doubt.known.or_else(|| limit(links, single))?;
    let closes: Vec<usize> = links
        .iter()
        .filter(|link| !link.typed && !link.firm && !link.separate && link.gap < limit)
        .map(|link| link.left)
        .collect();
    let join = |at: usize| joins[at] || closes.binary_search(&at).is_ok();
    let after = rejoined(words, spans, &join);
    let better = after.sound() && 2 * after.alone * before.tokens <= before.alone * after.tokens;
    better.then(|| {
        for at in closes {
            joins[at] = true;
        }
        limit
    })
}

fn absorb(word: &mut Word, next: Word) {
    let offset = word.text.len() as u32;
    word.text.push_str(&next.text);
    word.tabular_digits
        .extend(next.tabular_digits.into_iter().map(|mut d| {
            d.byte += offset;
            d
        }));
    word.bbox = word.bbox.union(&next.bbox);
    word.hyphen = next.hyphen;
    word.superscript_start = next.superscript_start.map(|at| at + offset);
    word.scripts.extend(next.scripts.into_iter().map(|mut run| {
        run.start += offset;
        run.end += offset;
        run
    }));
}

pub fn mend(
    words: &mut Vec<Word>,
    cells: &[Cell],
    ranges: &mut Vec<Range<usize>>,
    typed: impl Fn(usize) -> bool,
) {
    if words.len() != cells.len() || words.iter().filter(|w| alone(&w.text)).count() < 4 {
        return;
    }
    let mut spans: Vec<Range<usize>> = Vec::new();
    let mut links: Vec<Link> = Vec::new();
    let mut start = 0;
    for left in 0..words.len() {
        match gap(words, cells, left) {
            Some(gap) => links.push(Link {
                left,
                gap,
                typed: typed(cells[left + 1].first),
                firm: firm(&words[left].text, &words[left + 1].text),
                separate: separated(words, cells, left).unwrap_or(true),
            }),
            None => {
                spans.push(start..left + 1);
                start = left + 1;
            }
        }
    }
    let mut joins = vec![false; words.len()];
    let within = |span: &Range<usize>| {
        let from = links.partition_point(|l| l.left < span.start);
        let to = links.partition_point(|l| l.left + 1 < span.end);
        &links[from..to]
    };
    let mut groups: BTreeMap<(u32, i32), Vec<Range<usize>>> = BTreeMap::new();
    for span in &spans {
        let doubt = Doubt {
            least: 4,
            share: 0.5,
            known: None,
        };
        let line = std::slice::from_ref(span);
        settle(words, line, within(span), &doubt, &mut joins);
        let word = &words[span.start];
        let key = (word.font, (2.0 * word.size).round() as i32);
        groups.entry(key).or_default().push(span.clone());
    }
    let mut limits: Vec<f32> = Vec::new();
    let mut unsettled: Vec<(&Vec<Range<usize>>, Vec<Link>)> = Vec::new();
    let doubt = Doubt {
        least: 12,
        share: 0.2,
        known: None,
    };
    for spans in groups.values() {
        let links: Vec<Link> = spans
            .iter()
            .flat_map(|s| within(s).iter().copied())
            .collect();
        match settle(words, spans, &links, &doubt, &mut joins) {
            Some(limit) => limits.push(limit),
            None => unsettled.push((spans, links)),
        }
    }
    if !limits.is_empty() {
        let doubt = Doubt {
            least: 2,
            share: 0.15,
            known: Some(limits.iter().sum::<f32>() / limits.len() as f32),
        };
        for (spans, links) in unsettled {
            settle(words, spans, &links, &doubt, &mut joins);
        }
    }
    if !joins.contains(&true) {
        return;
    }
    // Preserve source character addresses alongside any joining. A merged
    // range can still contain generated whitespace. The redline reader
    // requires an exact character match before using it.
    if ranges.len() == words.len() {
        let mut kept = 0usize;
        for i in 0..ranges.len() {
            if i > 0 && joins[i - 1] {
                ranges[kept - 1].end = ranges[i].end;
            } else {
                ranges[kept] = ranges[i].clone();
                kept += 1;
            }
        }
        ranges.truncate(kept);
    }
    let mut mended: Vec<Word> = Vec::with_capacity(words.len());
    for (at, word) in std::mem::take(words).into_iter().enumerate() {
        match mended.last_mut().filter(|_| at > 0 && joins[at - 1]) {
            Some(last) => absorb(last, word),
            None => mended.push(word),
        }
    }
    *words = mended;
}

#[cfg(test)]
mod tests {
    use super::{Cell, mend};
    use librarian_core::layout::{Rect, Word};

    fn read(pieces: &[(&str, f32)]) -> String {
        let (mut words, mut cells, mut x) = (Vec::new(), Vec::new(), 0.0);
        for (index, (text, gap)) in pieces.iter().enumerate() {
            let bounds = Rect::new(x + 10.0 * gap, 0.0, 5.0 * text.len() as f32, 10.0);
            x = bounds.right();
            words.push(Word {
                text: (*text).into(),
                bbox: bounds,
                size: 10.0,
                ..Default::default()
            });
            cells.push(Cell {
                bounds,
                first: index,
            });
        }
        mend(&mut words, &cells, &mut Vec::new(), |_| false);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        texts.join(" ")
    }

    #[test]
    fn scattered_letters_join_and_separate_values_stay_apart() {
        let scattered = [
            ("T", 0.0),
            ("H", 0.2),
            ("E", 0.2),
            ("P", 0.6),
            ("R", 0.2),
            ("E", 0.2),
            ("S", 0.2),
            ("S", 0.2),
        ];
        assert_eq!(read(&scattered), "THE PRESS");
        let columns = [("B", 0.0), ("F", 1.1), ("G", 1.1), ("H", 1.1), ("N", 1.1)];
        assert_eq!(read(&columns), "B F G H N");
        let formula = [("x", 0.0), ("=", 0.2), ("b", 0.2), ("+", 0.2), ("c", 0.2)];
        assert_eq!(read(&formula), "x = b + c");
    }
}
