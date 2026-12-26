const LAST_CYRILLIC: char = '\u{52f}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Arabic,
    Hebrew,
    Left,
    Digit,
    Sign,
    Dash,
    Rate,
    Bracket,
    Quote,
    Other,
}

impl Kind {
    pub fn right_to_left(self) -> bool {
        matches!(self, Self::Arabic | Self::Hebrew)
    }

    fn strong(self) -> bool {
        self.right_to_left() || self == Self::Left
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub at: usize,
    pub from: usize,
    pub to: usize,
    pub turned: bool,
}

impl Step {
    fn single(at: usize, turned: bool) -> Self {
        Self {
            at,
            from: at,
            to: at,
            turned,
        }
    }
}

pub fn kind(c: char) -> Kind {
    match c {
        '0'..='9' | '\u{660}'..='\u{669}' | '\u{66b}' | '\u{66c}' | '\u{6f0}'..='\u{6f9}' => {
            Kind::Digit
        }
        '/' | '.' | ',' | ':' | '\u{60c}' | '\u{a0}' => Kind::Sign,
        '+' | '-' => Kind::Dash,
        '%' | '$' | '#' | '°' | '€' | '£' | '¥' | '\u{66a}' | '\u{2030}' => Kind::Rate,
        '(' | ')' | '[' | ']' | '{' | '}' => Kind::Bracket,
        '“' | '”' | '‘' | '’' => Kind::Quote,
        '\u{61b}' | '\u{61e}' | '\u{61f}' | '\u{6d4}' => Kind::Other,
        '\u{590}'..='\u{5ff}' | '\u{7c0}'..='\u{85f}' | '\u{fb1d}'..='\u{fb4f}' => Kind::Hebrew,
        '\u{600}'..='\u{7bf}'
        | '\u{860}'..='\u{8ff}'
        | '\u{fb50}'..='\u{fdff}'
        | '\u{fe70}'..='\u{fefe}' => Kind::Arabic,
        _ if c.is_alphabetic() => Kind::Left,
        _ => Kind::Other,
    }
}

pub fn garbled(letters: impl Iterator<Item = char>) -> bool {
    let (mut leftward, mut distant) = (false, false);
    for letter in letters {
        let kind = kind(letter);
        leftward |= kind.right_to_left();
        distant |= kind == Kind::Left && letter > LAST_CYRILLIC;
    }
    leftward && distant
}

pub fn word_kind(text: &str) -> Kind {
    if garbled(text.chars()) {
        return Kind::Left;
    }
    let mut found = Kind::Other;
    for kind in text.chars().map(kind) {
        match kind {
            Kind::Arabic | Kind::Hebrew => return kind,
            Kind::Left => found = Kind::Left,
            Kind::Digit if found == Kind::Other => found = Kind::Digit,
            _ => {}
        }
    }
    found
}

pub fn lean(kinds: impl Iterator<Item = Kind>) -> i64 {
    kinds
        .map(|kind| i64::from(kind.right_to_left()) - i64::from(kind == Kind::Left))
        .sum()
}

pub fn mostly_right_to_left(kinds: impl Iterator<Item = Kind>) -> bool {
    lean(kinds) > 0
}

fn onward(kinds: &[Kind], apart: &dyn Fn(usize) -> bool, start: usize) -> usize {
    let arabic = kinds[start..]
        .iter()
        .find(|kind| kind.strong())
        .is_some_and(|kind| *kind == Kind::Arabic);
    let enclosed = start > 0 && kinds[start - 1] == Kind::Bracket && !apart(start - 1);
    let mut inside = 0;
    let mut last = start;
    let mut lettered = kinds[start] == Kind::Left;
    while let Some(next) = (last + 1..kinds.len())
        .find(|&i| kinds[i].strong() || kinds[i] == Kind::Digit)
        .filter(|&i| !kinds[i].right_to_left())
    {
        let brackets = || (last + 1..next).filter(|&i| kinds[i] == Kind::Bracket);
        if enclosed && inside % 2 == 0 && brackets().next().is_some_and(apart) {
            break;
        }
        let whole = !(last..next).any(apart);
        let signed = next == last + 1
            || (next == last + 2
                && (kinds[last + 1] == Kind::Sign || (kinds[last + 1] == Kind::Dash && !arabic)));
        lettered |= kinds[next] == Kind::Left;
        if !(lettered || whole && signed) {
            break;
        }
        inside += brackets().count();
        last = next;
    }
    let follows = |last: usize, kind: Kind| kinds.get(last + 1) == Some(&kind) && !apart(last);
    if lettered && inside % 2 == 1 && follows(last, Kind::Bracket) {
        last += 1;
    }
    if (!arabic && follows(last, Kind::Rate)) || (lettered && follows(last, Kind::Quote)) {
        last += 1;
    }
    last
}

fn leftward(
    kinds: &[Kind],
    apart: &dyn Fn(usize) -> bool,
    from: usize,
    to: usize,
    out: &mut Vec<Step>,
) {
    let kinds = &kinds[from..to];
    let apart = |i: usize| apart(from + i);
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    while at < kinds.len() {
        if matches!(kinds[at], Kind::Left | Kind::Digit) {
            let last = onward(kinds, &apart, at);
            let hebrew = kinds[last + 1..]
                .iter()
                .find(|kind| kind.strong())
                .is_some_and(|kind| *kind == Kind::Hebrew);
            let free = at > runs.last().map_or(0, |run| run.1 + 1);
            let touching = |kind: Kind| free && kinds[at - 1] == kind && !apart(at - 1);
            let led = (hebrew && touching(Kind::Rate))
                || (kinds[at] == Kind::Left && touching(Kind::Quote));
            runs.push((at - usize::from(led), last));
            at = last;
        }
        at += 1;
    }
    let mut end = kinds.len();
    for (start, last) in runs.into_iter().rev() {
        out.extend((last + 1..end).rev().map(|i| Step::single(from + i, true)));
        out.extend((start..=last).map(|i| Step {
            at: from + i,
            from: from + start,
            to: from + last,
            turned: false,
        }));
        end = start;
    }
    out.extend((0..end).rev().map(|i| Step::single(from + i, true)));
}

pub fn logical(kinds: &[Kind], apart: impl Fn(usize) -> bool, right_to_left: bool) -> Vec<Step> {
    let mut out = Vec::with_capacity(kinds.len());
    if right_to_left {
        leftward(kinds, &apart, 0, kinds.len(), &mut out);
        return out;
    }
    let mut at = 0;
    while at < kinds.len() {
        if !kinds[at].right_to_left() {
            out.push(Step::single(at, false));
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while let Some(next) = (end..kinds.len())
            .find(|&i| kinds[i].strong())
            .filter(|&i| kinds[i].right_to_left())
        {
            end = next + 1;
        }
        leftward(kinds, &apart, at, end, &mut out);
        at = end;
    }
    out
}

pub fn breaks(steps: &[Step], apart: impl Fn(usize) -> bool) -> Vec<bool> {
    let mut seen = vec![false; steps.len()];
    let mut found = Vec::with_capacity(steps.len());
    let mut before: Option<Step> = None;
    for step in steps {
        found.push(before.is_some_and(|last| {
            if (last.from, last.to) == (step.from, step.to) {
                apart(last.at)
            } else if step.to < last.from {
                apart(step.to)
            } else if step.from > 0 && seen[step.from - 1] {
                apart(step.from - 1)
            } else {
                apart(last.to)
            }
        }));
        seen[step.at] = true;
        before = Some(*step);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(drawn: &str, right_to_left: bool) -> String {
        let (mut glyphs, mut apart) = (Vec::new(), Vec::new());
        for c in drawn.chars() {
            if c == ' ' {
                *apart.last_mut().unwrap() = true;
            } else {
                glyphs.push(c);
                apart.push(false);
            }
        }
        let kinds: Vec<Kind> = glyphs.iter().map(|&c| kind(c)).collect();
        let steps = logical(&kinds, |i| apart[i], right_to_left);
        let mut order: Vec<usize> = steps.iter().map(|step| step.at).collect();
        let open = breaks(&steps, |i| apart[i]);
        let mut text = String::new();
        for (step, open) in steps.iter().zip(open) {
            if open {
                text.push(' ');
            }
            text.push(glyphs[step.at]);
        }
        order.sort_unstable();
        assert!(
            order.into_iter().eq(0..glyphs.len()),
            "{drawn:?} {right_to_left}"
        );
        text
    }

    #[test]
    fn drawn_lines_return_to_reading_order_with_every_glyph_once() {
        for (drawn, right_to_left, logical) in [
            ("םולש", true, "שלום"),
            ("2024 ראוניב 15 םוי", true, "יום 15 בינואר 2024"),
            (".Microsoft Word תנכות", true, "תוכנת Microsoft Word."),
            ("ةنسلا يف %12.5 ةبسن", true, "نسبة 12.5% في السنة"),
            (
                "the word םולש םלוע means",
                false,
                "the word עולם שלום means",
            ),
            ("section 4 of 9", false, "section 4 of 9"),
        ] {
            assert_eq!(read(drawn, right_to_left), logical);
        }
    }

    #[test]
    fn mixed_lines_of_any_shape_keep_every_glyph() {
        let signs: Vec<char> = "אبa1 .-%(“".chars().collect();
        let mut state = 7u32;
        for length in 1..400usize {
            let drawn: String = (0..length % 24 + 1)
                .map(|at| {
                    state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    let next = signs[(state >> 16) as usize % signs.len()];
                    if at == 0 && next == ' ' { 'a' } else { next }
                })
                .collect();
            for right_to_left in [false, true] {
                read(&drawn, right_to_left);
            }
        }
    }
}
