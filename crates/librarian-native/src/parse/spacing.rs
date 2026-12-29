use super::fluency;
use librarian_core::layout::{Rect, Word};
use std::collections::{BTreeMap, HashMap, HashSet};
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
        .filter(|link| !link.typed && !link.firm && link.gap < limit)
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

/// Join the pieces of words in lines whose letters all stand apart. A gap divides
/// a word only where it is wider than the usual one of its line.
pub fn close(
    words: &mut Vec<Word>,
    cells: &mut Vec<Cell>,
    gaps: &[(u32, f32)],
    typed: impl Fn(usize) -> bool,
) {
    const LEAST: usize = 6;
    if words.len() != cells.len() {
        return;
    }
    let mut lines: HashMap<u32, (Vec<f32>, usize)> = HashMap::new();
    for (line, gap) in gaps.iter().filter(|(_, gap)| (-0.3..LOOSEST).contains(gap)) {
        lines.entry(*line).or_default().0.push(*gap);
    }
    lines.retain(|_, (gaps, _)| gaps.len() >= LEAST && gaps.iter().any(|gap| *gap > 0.1));
    if lines.is_empty() {
        return;
    }
    for (word, cell) in words.iter().zip(cells.iter()) {
        if let Some((_, blanks)) = lines.get_mut(&word.line) {
            *blanks += usize::from(typed(cell.first));
        }
    }
    let limits: HashMap<u32, (f32, f32)> = lines
        .into_iter()
        .map(|(line, (mut gaps, blanks))| {
            gaps.sort_by(f32::total_cmp);
            let (usual, wide) = (gaps[gaps.len() / 2], gaps[gaps.len() * 4 / 5]);
            // Where the file has blanks of its own, a gap means less. In an evenly
            // set line, any wider gap means a blank.
            let most = if blanks * 12 >= gaps.len() {
                0.12
            } else {
                0.06
            };
            let more = (0.02 + 3.0 * (wide - usual)).min(most);
            (line, (usual, usual.clamp(0.0, 0.3) + more))
        })
        .collect();
    let lettered = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’' | '-');
    let plain = |text: &str| {
        text.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let clear = |at: usize| {
        at == 0
            || at == words.len()
            || words[at - 1].line != words[at].line
            || typed(cells[at].first)
    };
    // What stands between blanks elsewhere on the page is a word of its own.
    let own: HashSet<String> = (0..words.len())
        .filter(|at| clear(*at) && clear(at + 1))
        .map(|at| plain(&words[at].text))
        .collect();
    let whole = (0..words.len()).map(|left| {
        limits.get(&words[left].line).is_some_and(|(usual, limit)| {
            let (gap, spread) = (gap(words, cells, left), *usual > 0.05);
            gap.is_some_and(|gap| gap < *limit) && {
                let (one, two) = (&words[left].text, &words[left + 1].text);
                // A capital after a small letter begins a word.
                let begins =
                    one.ends_with(char::is_lowercase) && two.starts_with(char::is_uppercase);
                let known = || own.contains(&plain(one)) && own.contains(&plain(two));
                let letters = one.ends_with(lettered) && two.starts_with(lettered);
                // In a line set wide, the usual gap divides no signs either.
                let even = spread && gap.is_some_and(|gap| gap < usual + 0.02);
                ((letters && !firm(one, two)) || even)
                    && !typed(cells[left + 1].first)
                    && !begins
                    && (spread || !known())
            }
        })
    });
    let whole: Vec<bool> = whole.collect();
    unite(words, cells, &whole);
}

/// Put the words together that are joined to the next one.
fn unite(words: &mut Vec<Word>, cells: &mut Vec<Cell>, joins: &[bool]) {
    if !joins.contains(&true) {
        return;
    }
    let mut kept: Vec<Cell> = Vec::with_capacity(cells.len());
    let mut mended: Vec<Word> = Vec::with_capacity(words.len());
    let pieces = std::mem::take(words).into_iter().zip(std::mem::take(cells));
    for (at, (word, cell)) in pieces.enumerate() {
        match (mended.last_mut(), kept.last_mut()) {
            (Some(last), Some(own)) if at > 0 && joins[at - 1] => {
                absorb(last, word);
                own.bounds = own.bounds.union(&cell.bounds);
            }
            _ => {
                mended.push(word);
                kept.push(cell);
            }
        }
    }
    (*words, *cells) = (mended, kept);
}

pub fn mend(words: &mut Vec<Word>, cells: &mut Vec<Cell>, typed: impl Fn(usize) -> bool) {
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
    unite(words, cells, &joins);
}

/// Put together the letters of a title that is typed with a blank behind each of them.
/// Such a row can also be a grid, a key or a scale. The word stands elsewhere on the page
/// too, or its letters follow each other as in a language.
pub fn spread(words: &mut Vec<Word>, cells: &mut Vec<Cell>) {
    const LEAST: usize = 4;
    const ROWS: usize = 4;
    if words.len() != cells.len() {
        return;
    }
    let single = |word: &Word| {
        letters(&word.text) == 1
            && word.text.chars().filter(|c| c.is_alphanumeric()).count() == 1
            && !word.text.contains(dense)
    };
    let mut rows: Vec<(Range<usize>, Vec<f32>)> = Vec::new();
    let mut from = 0;
    while from < words.len() {
        let mut gaps = Vec::new();
        for (left, pair) in words[from..].windows(2).enumerate() {
            let (one, two) = (&pair[0], &pair[1]);
            let run = single(one)
                && single(two)
                && one.text.ends_with(char::is_alphabetic)
                && two.text.starts_with(char::is_alphabetic);
            match gap(words, cells, from + left).filter(|_| run) {
                Some(gap) => gaps.push(gap),
                None => break,
            }
        }
        let to = from + gaps.len() + 1;
        if to - from >= LEAST {
            rows.push((from..to, gaps));
        }
        from = to;
    }
    let plain = |text: &str| {
        text.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let known: HashSet<String> = match rows.is_empty() {
        true => HashSet::new(),
        false => words.iter().map(|word| plain(&word.text)).collect(),
    };
    let many = rows.len() > ROWS;
    let mut joins = vec![false; words.len()];
    for (row, gaps) in rows {
        let mut sorted = gaps.clone();
        sorted.sort_by(f32::total_cmp);
        let usual = sorted[sorted.len() / 2];
        // Two blanks divide the words.
        let within = |gap: &f32| *gap <= (1.45 * usual).max(usual + 0.1);
        let mut parts = vec![String::new()];
        for (at, word) in words[row.clone()].iter().enumerate() {
            if at > 0 && !within(&gaps[at - 1]) {
                parts.push(String::new());
            }
            parts.last_mut().unwrap().push_str(&word.text);
        }
        let parts: Vec<String> = parts.iter().map(|part| plain(part)).collect();
        let long = || parts.iter().filter(|part| part.chars().count() >= LEAST);
        let letters: HashSet<char> = parts.iter().flat_map(|part| part.chars()).collect();
        let early = letters
            .iter()
            .all(|c| matches!(c, 'a'..='h' | 'а'..='з' | 'α'..='θ'));
        let least = if row.len() > LEAST { 0.3 } else { 0.9 };
        let likely = || fluency::likely(parts.iter().map(String::as_str));
        let seen = long().count() > 0 && long().all(|part| known.contains(part));
        let spelled = !many && !early && likely().is_some_and(|margin| margin >= least);
        if (0.1..=LOOSEST).contains(&usual) && letters.len() >= 3 && (seen || spelled) {
            for (at, gap) in gaps.iter().enumerate() {
                joins[row.start + at] = within(gap);
            }
        }
    }
    unite(words, cells, &joins);
}

#[cfg(test)]
mod tests {
    use super::{Cell, close, mend, spread};
    use librarian_core::layout::{Rect, Word};

    fn line(pieces: &[(&str, f32)]) -> (Vec<Word>, Vec<Cell>) {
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
        (words, cells)
    }

    fn joined(words: &[Word]) -> String {
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        texts.join(" ")
    }

    fn read(pieces: &[(&str, f32)]) -> String {
        let (mut words, mut cells) = line(pieces);
        mend(&mut words, &mut cells, |_| false);
        joined(&words)
    }

    #[test]
    fn a_title_typed_with_blanks_is_read_as_words() {
        let title = |text: &str, before: &str| {
            let mut pieces = vec![(before, 0.0)];
            for (at, word) in text.split(' ').enumerate() {
                for (place, letter) in word.char_indices() {
                    let gap = if place > 0 || at == 0 { 0.3 } else { 0.9 };
                    pieces.push((&word[place..place + letter.len_utf8()], gap));
                }
            }
            let (mut words, mut cells) = line(&pieces);
            spread(&mut words, &mut cells);
            assert_eq!(words.len(), cells.len());
            joined(&words[1..])
        };
        assert_eq!(title("ZAWIADOMIENIE", "12"), "ZAWIADOMIENIE");
        assert_eq!(title("ΠΕΡΙΦΕΡΕΙΑ ΑΤΤΙΚΗΣ", "12"), "ΠΕΡΙΦΕΡΕΙΑ ΑΤΤΙΚΗΣ");
        assert_eq!(title("ABDEG", "12"), "A B D E G");
        assert_eq!(title("RLRLLR", "12"), "R L R L L R");
        assert_eq!(title("JFMAMJJASOND", "12"), "J F M A M J J A S O N D");
        assert_eq!(title("XKCD", "12"), "X K C D");
        assert_eq!(title("XKCD", "xkcd"), "XKCD");
    }

    #[test]
    fn a_gap_counts_against_the_letter_spacing_of_its_line() {
        let place = |x: f32, first| Cell {
            bounds: Rect::new(x, 0.0, 20.0, 10.0),
            first,
        };
        let word = |text: &str, x: f32| Word {
            text: text.into(),
            bbox: Rect::new(x, 0.0, 20.0, 10.0),
            size: 10.0,
            ..Default::default()
        };
        let joined = |usual: f32| {
            let mut words = vec![word("isol", 0.0), word("ates", 21.2), word("were", 45.0)];
            let mut cells = vec![place(0.0, 0), place(21.2, 4), place(45.0, 8)];
            let mut gaps: Vec<_> = (0..9).map(|k| (0, usual + 0.01 * (k - 4) as f32)).collect();
            gaps.extend([(0, 0.12), (0, 0.38)]);
            close(&mut words, &mut cells, &gaps, |_| false);
            assert_eq!(words.len(), cells.len());
            words.len()
        };
        assert_eq!((joined(0.08), joined(0.0)), (2, 3));
        let mut words = vec![word("ALLEN", 0.0), word(".", 21.2), word("MSJ", 42.5)];
        let mut cells = vec![place(0.0, 0), place(21.2, 5), place(42.5, 6)];
        close(&mut words, &mut cells, &[(0, 0.12); 9], |_| false);
        assert_eq!(words.len(), 1);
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
