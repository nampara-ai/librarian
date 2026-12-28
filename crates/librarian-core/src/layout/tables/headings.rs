//! What a label of a table heading names, read from the line below it: a
//! wrapped heading goes on in that line, the name of a group spans several
//! of its entries.
use super::Rect;

/// How far apart the lines of one heading stand at most, in type sizes.
const PITCH: f32 = 1.3;
/// Lines nearer to each other than this are one row, in type sizes.
pub(super) const CLOSE: f32 = 0.8;
/// How far from the middle of its columns a label may stand, in type sizes.
const OFF: f32 = 0.8;

/// A label and the columns it stands over.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Label {
    pub ink: Rect,
    pub span: (usize, usize),
    pub text: String,
}

impl Label {
    fn beside(&self) -> bool {
        self.span == (0, 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Names {
    /// The label is the first line of a heading over these columns.
    On((usize, usize)),
    /// The label names all of these columns.
    All((usize, usize)),
    /// Nothing stands below the label.
    Nothing,
    /// The line below does not tell.
    Open,
}

/// Whether a text ends in a year, also with a mark for a note behind it.
fn dated(text: &str) -> bool {
    let year = |text: &str| {
        let text = text.trim_end_matches(|c: char| !c.is_alphanumeric());
        let from = text.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let digits = &text[from..];
        digits.len() == 4
            && (digits.starts_with("19") || digits.starts_with("20"))
            && !text[..from].ends_with([',', '.', '$'])
    };
    let mark = text.trim_end_matches(|c: char| !c.is_alphanumeric());
    year(text) || year(mark.trim_end_matches(char::is_alphanumeric)) || {
        let mut letters = mark.chars();
        letters.next_back();
        year(letters.as_str())
    }
}

/// The groups of a line such as "Shares, Price, Shares, Price": how many
/// entries repeat below each of the names above.
fn pattern(names: &[&Label], entries: &[&Label]) -> Option<usize> {
    let each = entries.len() / names.len().max(2);
    let differ = |labels: &[&Label]| {
        (1..labels.len()).all(|at| labels[..at].iter().all(|l| l.text != labels[at].text))
    };
    (names.len() >= 2
        && each >= 2
        && entries.len() == each * names.len()
        && differ(names)
        && differ(&entries[..each])
        && (each..entries.len()).all(|at| entries[at].text == entries[at - each].text))
    .then_some(each)
}

/// What each label of a line names. `next` is the line below it, `below` the
/// headings of the row to which that line belongs, `step` the distance of the
/// two lines, and `parted` tells whether a line is drawn below a label.
pub(super) fn named(
    line: &[Label],
    next: &[Label],
    below: &[Label],
    step: f32,
    size: f32,
    parted: impl Fn(&Rect) -> bool,
) -> Vec<Names> {
    let slack = 0.1 * size;
    let meets = |a: &Rect, b: &Rect| a.x < b.right() - slack && a.right() > b.x + slack;
    let over = |label: &Label, line: &[Label]| -> Vec<usize> {
        let met = |at: &usize| meets(&label.ink, &line[*at].ink);
        (0..line.len()).filter(met).collect()
    };
    let centred = |label: &Label, from: &Label, to: &Label| {
        ((from.ink.x + to.ink.right()) / 2.0 - label.ink.cx()).abs() < OFF * size
    };
    let names: Vec<&Label> = line.iter().filter(|l| !l.beside()).collect();
    let entries: Vec<&Label> = below.iter().filter(|l| !l.beside()).collect();
    let each = pattern(&names, &entries);
    line.iter()
        .map(|label| {
            let under = over(label, below);
            let group = names.iter().position(|l| *l == label);
            if let (Some(each), Some(group)) = (each, group) {
                let (from, to) = (entries[group * each], entries[(group + 1) * each - 1]);
                let first = under.len() == 1 && below[under[0]] == *from;
                if first && (from.ink.x - label.ink.x).abs() < size || centred(label, from, to) {
                    return Names::All((from.span.0, to.span.1));
                }
            }
            let &[only] = under.as_slice() else {
                return if under.is_empty() {
                    Names::Nothing
                } else {
                    Names::Open
                };
            };
            // The widest run of entries around the middle of the label that
            // no other label of the line stands over.
            let free = |from: usize, to: usize| {
                let (left, right) = (below[from].ink.x, below[to].ink.right());
                !line
                    .iter()
                    .any(|l| l != label && l.ink.x < right && l.ink.right() > left)
            };
            let mut run: Option<(usize, usize)> = None;
            for from in (0..=only).filter(|&at| at == only || !below[at].beside()) {
                for to in only..below.len() {
                    if to - from > run.map_or(0, |r| r.1 - r.0)
                        && centred(label, &below[from], &below[to])
                        && free(from, to)
                    {
                        run = Some((from, to));
                    }
                }
            }
            let span = |(from, to): (usize, usize)| (below[from].span.0, below[to].span.1);
            let plain = |l: &Label| !l.text.contains(char::is_alphabetic);
            let held = run.map_or(&below[..0], |(from, to)| &below[from..=to]);
            // Years and numbers are complete headings, and so is a date.
            let complete =
                held.iter().all(|l| dated(&l.text)) || dated(&label.text) || held.iter().all(plain);
            let line_between = parted(&label.ink);
            let near = step > 0.0 && step < PITCH * size && !line_between;
            match run {
                Some(run) if complete => Names::All(span(run)),
                _ if near && over(label, next).len() == 1 => Names::On(below[only].span),
                Some(run) if line_between => Names::All(span(run)),
                _ => Names::Open,
            }
        })
        .collect()
}

/// Whether a line of labels is the upper part of the headings below it.
pub(super) fn goes_on(names: &[Names]) -> bool {
    names.iter().any(|n| matches!(n, Names::On(_)))
        && names
            .iter()
            .all(|n| matches!(n, Names::On(_) | Names::Nothing))
}

/// Settles which columns each label of a line takes when two of them would
/// share one: first the columns that the line below names for a label, then
/// those that its position gives.
pub(super) fn apart(
    spans: &mut [(usize, usize)],
    named: &[Option<(usize, usize)>],
    wide: &[(usize, usize)],
) {
    let meets = |spans: &[(usize, usize)], at: usize, span: (usize, usize)| {
        let mut others = spans.iter().enumerate().filter(|(other, _)| *other != at);
        others.any(|(_, o)| o.0 <= span.1 && o.1 >= span.0)
    };
    for by_name in [true, false] {
        for at in 0..spans.len() {
            let Some(name) = named[at] else { continue };
            let span = if by_name { name } else { wide[at] };
            if meets(spans, at, spans[at]) && !meets(spans, at, span) {
                spans[at] = span;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(labels: &[(f32, f32, usize, &str)]) -> Vec<Label> {
        labels
            .iter()
            .map(|&(x, w, column, text)| Label {
                ink: Rect::new(x, 0.0, w, 10.0),
                span: (column, column),
                text: text.into(),
            })
            .collect()
    }

    fn read(upper: &[Label], lower: &[Label], step: f32, drawn: bool) -> Vec<Names> {
        named(upper, lower, lower, step, 10.0, |_| drawn)
    }

    #[test]
    fn a_heading_goes_on_in_the_next_line_or_names_its_group() {
        use Names::{All, On, Open};
        let amounts = line(&[
            (100., 40., 1, "Shares"),
            (160., 40., 2, "Value"),
            (220., 40., 3, "Price"),
        ]);
        let grant = line(&[(160., 40., 0, "Grant")]);
        assert_eq!(read(&grant, &amounts, 11.0, false), [On((2, 2))]);
        assert_eq!(read(&grant, &amounts, 14.0, true), [All((1, 3))]);
        assert_eq!(read(&grant, &amounts, 14.0, false), [Open]);

        let years = line(&[
            (100., 40., 1, "2012"),
            (160., 40., 2, "2011(a)"),
            (220., 40., 3, "2010"),
        ]);
        assert_eq!(read(&grant, &years, 11.0, false), [All((1, 3))]);

        let pairs = line(&[
            (100., 40., 1, "Shares"),
            (160., 40., 2, "Price"),
            (220., 40., 3, "Shares"),
            (280., 40., 4, "Price"),
        ]);
        let groups = line(&[(100., 20., 1, "Male"), (220., 30., 3, "Female")]);
        assert_eq!(
            read(&groups, &pairs, 11.0, false),
            [All((1, 2)), All((3, 4))]
        );
        // A wrapped heading repeats its first line as well.
        let wrapped = line(&[(100., 20., 1, "Net"), (220., 20., 3, "Net")]);
        let on = read(&wrapped, &pairs, 11.0, false);
        assert_eq!(on, [On((1, 1)), On((3, 3))]);
        assert!(goes_on(&on));
    }

    #[test]
    fn no_column_stands_below_two_labels() {
        let named = [Some((1, 2)), Some((3, 4))];
        let mut spans = [(1, 2), (2, 4)];
        apart(&mut spans, &named, &[(1, 1), (2, 4)]);
        assert_eq!(spans, [(1, 2), (3, 4)]);
        let mut spans = [(1, 3), (3, 4)];
        apart(&mut spans, &[Some((1, 3)), None], &[(1, 2), (3, 4)]);
        assert_eq!(spans, [(1, 2), (3, 4)]);
        let mut spans = [(1, 1), (1, 1)];
        apart(&mut spans, &[None, Some((1, 2))], &[(1, 1), (1, 1)]);
        assert_eq!(spans, [(1, 1), (1, 1)]);
    }
}
