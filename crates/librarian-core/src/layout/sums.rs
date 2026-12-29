//! The sums that the numbers of a table obey. A total that is the sum of the
//! amounts above it proves them all: a single wrong digit would break it. Where
//! a sum comes out in the other columns and not in one, that column holds a
//! misread digit, a fault of the table or an error in print. A number is changed
//! only in a scan, where the reader itself doubts a digit: see [`settle`].

mod settle;

use super::{Cell, Document, DocumentInput, PageInput, Role, Tier, Word};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub use settle::settle;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How much evidence a sum needs, in bits: how unlikely it is that numbers of
/// this length add up by chance. A sum seen in one line only needs more.
const ENOUGH: f32 = 5.0;
const ALONE: f32 = 4.0;
/// To speak of an error from one other line takes more evidence.
const CERTAIN: f32 = 10.0;
/// At most this many amounts make a sum.
const MOST: usize = 400;
/// A table with fewer amounts is not looked at.
const FEW: usize = 6;
/// Longer numbers are codes.
const DIGITS: usize = 18;

/// The sums of one table.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableSums {
    /// The table element.
    pub table: String,
    /// How many of its cells hold an amount.
    pub amounts: u32,
    /// The amounts, as row and column, that take part in a sum that comes out.
    pub proved: Vec<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub broken: Vec<BrokenSum>,
    /// The amounts of a scan in which the sums settled a doubtful digit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settled: Vec<Settled>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Settled {
    pub cell: [u32; 2],
    /// What was read first.
    pub read: String,
}

/// A sum that comes out in other columns or rows and not here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BrokenSum {
    pub total: [u32; 2],
    pub terms: Vec<SumTerm>,
    /// The printed total less the sum of the terms.
    pub off: String,
    /// The one amount that would make the sums come out: a column and a row that
    /// cross in it ask for the same value, or a single digit or separator of it
    /// read otherwise is enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub likely: Option<OtherReading>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SumTerm {
    pub cell: [u32; 2],
    /// Whether the amount is taken away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub less: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OtherReading {
    pub cell: [u32; 2],
    /// The value that the sums ask for.
    pub value: String,
}

/// Which sign parts the decimals.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Point,
    Comma,
}

#[derive(Clone, Copy)]
struct Amount {
    value: i128,
    /// Decimal places in print.
    places: u32,
    /// All digits in print.
    digits: u32,
    /// A dash.
    nil: bool,
}

const CODES: [&str; 32] = [
    "US", "USD", "EUR", "GBP", "CHF", "CAD", "AUD", "NZD", "JPY", "CNY", "RMB", "INR", "HKD",
    "SGD", "SEK", "NOK", "DKK", "PLN", "CZK", "TRY", "RUB", "BRL", "MXN", "ZAR", "KRW", "C", "A",
    "NZ", "HK", "Rs", "kr", "Fr",
];

fn currency(text: &str) -> &str {
    let rest = text.trim_start_matches(|c: char| c.is_whitespace() || "$€£¥₹₽₩₺".contains(c));
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    if end > 0 && CODES.contains(&&rest[..end]) {
        rest[end..]
            .trim_start_matches(|c: char| c == '.' || c.is_whitespace() || "$€£¥".contains(c))
    } else {
        rest
    }
}

fn dash(c: char) -> bool {
    matches!(c, '-' | '‐' | '‑' | '‒' | '–' | '—' | '―' | '−')
}

/// The digits of an amount and how many of them are decimals.
fn digits(body: &str, style: Style) -> Option<(String, u32)> {
    let marks: Vec<char> = body.chars().filter(|c| !c.is_ascii_digit()).collect();
    let groups: Vec<&str> = body.split(|c: char| !c.is_ascii_digit()).collect();
    if groups.iter().skip(1).any(|group| group.is_empty()) {
        return None;
    }
    let joined = groups.concat();
    if joined.is_empty() || joined.len() > DIGITS {
        return None;
    }
    let decimal = if style == Style::Point { '.' } else { ',' };
    // Thousands: groups of three, or of two before the last as in India.
    let grouped = |groups: &[&str], marks: &[char]| {
        let Some((last, others)) = groups.split_last().filter(|(_, others)| !others.is_empty())
        else {
            return !groups[0].is_empty();
        };
        let same = marks.windows(2).all(|pair| pair[0] == pair[1]);
        let sizes = |size: usize| {
            (1..=size).contains(&others[0].len()) && others[1..].iter().all(|g| g.len() == size)
        };
        same && marks.iter().all(|mark| *mark != decimal)
            && last.len() == 3
            && (sizes(3) || sizes(2))
    };
    if marks.last() == Some(&decimal) {
        let whole = groups.len() - 1;
        let bare = whole == 1 && groups[0].is_empty();
        return (bare || grouped(&groups[..whole], &marks[..whole - 1]))
            .then(|| (joined.clone(), groups[whole].len() as u32));
    }
    // A misread sign between two groups of three is still one between groups.
    let mixed = marks.len() > 1
        && (1..=3).contains(&groups[0].len())
        && groups[1..].iter().all(|group| group.len() == 3);
    (grouped(&groups, &marks) || mixed).then_some((joined, 0))
}

fn amount(text: &str, style: Style) -> Option<Amount> {
    let text = text.trim();
    if text.is_empty() || text.len() > 48 || text.contains(['%', '‰']) {
        return None;
    }
    let mut rest = currency(text);
    if !rest.is_empty() && rest.chars().all(|c| dash(c) || c.is_whitespace()) {
        return Some(Amount {
            value: 0,
            places: 0,
            digits: 0,
            nil: true,
        });
    }
    let mut negative = false;
    let mut open = false;
    while let Some(first) = rest.chars().next() {
        if first == '(' && !open {
            open = true;
        } else if dash(first) && !negative {
            negative = true;
        } else if first != '+' {
            break;
        }
        rest = currency(&rest[first.len_utf8()..]);
    }
    let separator = |c: char| {
        matches!(
            c,
            '.' | ',' | '\'' | '’' | ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}'
        )
    };
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && !separator(c))
        .unwrap_or(rest.len());
    let body = rest[..end].trim_end_matches(separator);
    let mut after = rest[body.len()..].trim_start_matches(|c: char| c == '.' || c.is_whitespace());
    if let Some(closed) = after.strip_prefix(')') {
        negative |= open;
        after = closed.trim_start();
    } else if open {
        negative = true;
    }
    if let Some(minus) = after.chars().next().filter(|c| dash(*c)) {
        negative = true;
        after = &after[minus.len_utf8()..];
    }
    // A mark of a note may follow, and the currency.
    let note = currency(after).trim();
    let inner = note.trim_start_matches('(').trim_end_matches(')');
    let bracketed = inner.len() < note.len();
    let small = |c: char| {
        c.is_ascii_lowercase() || "*†‡§".contains(c) || bracketed && c.is_ascii_alphanumeric()
    };
    if inner.chars().count() > 2 || !inner.chars().all(small) {
        return None;
    }
    let plain: String = body
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let (digits, places) = digits(&plain, style)?;
    let value: i128 = digits.parse().ok()?;
    Some(Amount {
        value: if negative { -value } else { value },
        places,
        digits: digits.len() as u32,
        nil: false,
    })
}

type Place = (u32, u32);
/// The numbers of one column or row by their place in it.
type Line = BTreeMap<u32, i128>;
/// The place of a total, and those of its terms with their signs.
type Shape = (u32, Vec<(u32, i8)>);
/// The evidence for a shape in each line where it holds.
type Held = BTreeMap<u32, f32>;

#[derive(Clone)]
struct Broken {
    down: bool,
    line: u32,
    shape: Shape,
    off: i128,
    /// The evidence for this sum in the other lines.
    bits: f32,
}

#[derive(Default)]
struct Found {
    proved: BTreeSet<Place>,
    /// Every sum that holds elsewhere and does not come out.
    fails: Vec<Broken>,
    /// Those of them to report.
    broken: Vec<Broken>,
    /// Values that a column and a row ask for in the cell where they cross.
    crossing: BTreeSet<(Place, i128)>,
}

struct Grid {
    printed: HashMap<Place, Amount>,
    /// All amounts in the smallest printed unit of the table.
    values: BTreeMap<Place, i128>,
    places: u32,
}

fn year(text: &str) -> bool {
    let text = text.trim();
    text.len() == 4
        && (text.starts_with("19") || text.starts_with("20"))
        && text.bytes().all(|b| b.is_ascii_digit())
}

impl Grid {
    fn new(cells: &[Cell], style: Style) -> Self {
        let head = cells.iter().filter(|cell| cell.header);
        let head = head.map(|cell| cell.row + cell.rowspan).max().unwrap_or(0);
        let single = cells
            .iter()
            .filter(|cell| cell.row >= head && cell.rowspan == 1 && cell.colspan == 1);
        let mut rows: BTreeMap<u32, Vec<(&Cell, Amount)>> = BTreeMap::new();
        for cell in single {
            if let Some(amount) = amount(&cell.text, style) {
                rows.entry(cell.row).or_default().push((cell, amount));
            }
        }
        // A row of years is a heading.
        rows.retain(|_, row| !row.iter().all(|(cell, _)| year(&cell.text)));
        let printed: HashMap<Place, Amount> = rows
            .into_values()
            .flatten()
            .map(|(cell, amount)| ((cell.row, cell.col), amount))
            .collect();
        let places = printed.values().map(|a| a.places).max().unwrap_or(0).min(9);
        let values = printed.iter().map(|(place, amount)| {
            let scale = 10i128.pow(places.saturating_sub(amount.places));
            (*place, amount.value * scale)
        });
        Self {
            values: values.collect(),
            printed,
            places,
        }
    }

    fn lines(&self, down: bool) -> BTreeMap<u32, Line> {
        let mut out: BTreeMap<u32, Line> = BTreeMap::new();
        for (&(row, col), &value) in &self.values {
            let (line, at) = if down { (col, row) } else { (row, col) };
            out.entry(line).or_default().insert(at, value);
        }
        out
    }

    /// The last printed place of these amounts.
    fn unit(&self, cells: impl Iterator<Item = Place>) -> i128 {
        let places = cells.filter_map(|cell| self.printed.get(&cell).map(|a| a.places));
        10i128.pow(self.places.saturating_sub(places.max().unwrap_or(0)))
    }

    fn decimal(&self, value: i128, places: u32) -> String {
        let value = value / 10i128.pow(self.places.saturating_sub(places));
        let digits = format!("{:0>1$}", value.unsigned_abs(), places as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - places as usize);
        let sign = if value < 0 { "-" } else { "" };
        let point = if part.is_empty() { "" } else { "." };
        format!("{sign}{whole}{point}{part}")
    }
}

fn divisor(a: u128, b: u128) -> u128 {
    if b == 0 { a } else { divisor(b, a % b) }
}

fn bits(value: f32) -> f32 {
    value.max(1.0).log2()
}

/// The sums within one line. `back` reads it from its end, for totals that
/// stand above or before their parts.
fn relations(line: &Line, back: bool) -> Vec<(Shape, f32)> {
    let mut order: Vec<u32> = line.keys().copied().collect();
    if back {
        order.reverse();
    }
    let unit = line.values().fold(0, |d, v| divisor(v.unsigned_abs(), d));
    let unit = unit.max(1) as f32;
    let rows = bits(order.len().max(2) as f32);
    let mut out = Vec::new();
    // What has not yet gone into a total.
    let mut open: Vec<u32> = Vec::new();
    for at in order {
        let total = line[&at];
        let found = (total != 0)
            .then(|| ending(line, &open, total))
            .flatten()
            .map(|(signs, tries)| {
                let terms: Vec<(u32, i8)> = open[open.len() - signs.len()..]
                    .iter()
                    .copied()
                    .zip(signs)
                    .collect();
                let mut sizes: Vec<u128> =
                    terms.iter().map(|(i, _)| line[i].unsigned_abs()).collect();
                sizes.sort_unstable_by(|a, b| b.cmp(a));
                // A sum of one large and one small number says little.
                let size = total.unsigned_abs().min(2 * sizes[1]) as f32;
                let bits = bits(size / unit + 1.0) - bits(tries as f32) - rows;
                (terms, bits)
            })
            .filter(|(_, bits)| *bits > 0.0);
        if let Some((terms, bits)) = found {
            open.truncate(open.len() - terms.len());
            out.push(((at, terms), bits));
        }
        open.push(at);
    }
    out
}

/// How the last of the open amounts make this total, and how many ways were
/// tried before: all added, the first less the others, or, for three and four,
/// any signs.
fn ending(line: &Line, open: &[u32], total: i128) -> Option<(Vec<i8>, usize)> {
    let mut tries = 0;
    let mut filled = 0;
    let mut sum = 0;
    let all: i128 = open.iter().map(|at| line[at]).sum();
    if open.len() <= MOST && open.iter().filter(|at| line[at] != 0).count() > 1 && all == total {
        return Some((vec![1; open.len()], 1));
    }
    for (count, at) in (1..=MOST).zip(open.iter().rev()) {
        let value = line[at];
        filled += usize::from(value != 0);
        let others = sum;
        sum += value;
        if count < 2 {
            continue;
        }
        tries += if count < 5 { 1 << (count - 1) } else { 2 };
        if filled < 2 {
            continue;
        }
        if sum == total {
            return Some((vec![1; count], tries));
        }
        let rest = &open[open.len() - count + 1..];
        if value - others == total && rest.iter().all(|at| line[at] != value) {
            let mut signs = vec![-1; count];
            signs[0] = 1;
            return Some((signs, tries));
        }
        if (3..=4).contains(&count) {
            let last = &open[open.len() - count..];
            for mask in 1..(1u32 << (count - 1)) - 1 {
                let signs = (0..count).map(|i| {
                    let less = i > 0 && mask >> (i - 1) & 1 == 1;
                    if less { -1i8 } else { 1 }
                });
                let signs: Vec<i8> = signs.collect();
                let terms = last.iter().zip(&signs).map(|(at, sign)| (line[at], *sign));
                let sum: i128 = terms.clone().map(|(v, sign)| v * i128::from(sign)).sum();
                // Equal amounts added and taken away say nothing.
                let idle = |(value, sign): (i128, i8)| {
                    value != 0 && terms.clone().any(|other| other == (value, -sign))
                };
                if sum == total && !terms.clone().any(idle) {
                    return Some((signs, tries));
                }
            }
        }
    }
    None
}

/// Whether the terms make the total when some of them change their signs, as in
/// a line that writes its costs another way, or whether two of them cancel.
fn resigned(terms: &[(u32, i128, i128)], total: i128) -> bool {
    let idle = |(_, value, sign): &(u32, i128, i128)| {
        *value != 0 && terms.iter().any(|(_, v, s)| (*v, *s) == (*value, -sign))
    };
    let flipped = |mask: u32| {
        let signed = terms.iter().enumerate().map(|(i, (_, value, sign))| {
            if mask >> i & 1 == 1 {
                -value * sign
            } else {
                value * sign
            }
        });
        signed.sum::<i128>()
    };
    terms.iter().any(idle)
        || terms.len() <= 10 && (1..1 << terms.len()).any(|mask| flipped(mask) == total)
}

fn check(grid: &Grid) -> Found {
    let mut out = Found::default();
    let mut suspects: Vec<Broken> = Vec::new();
    for down in [true, false] {
        let lines = grid.lines(down);
        let mut shapes: BTreeMap<Shape, Held> = BTreeMap::new();
        for (at, line) in &lines {
            for (shape, bits) in [false, true].iter().flat_map(|back| relations(line, *back)) {
                shapes.entry(shape).or_default().insert(*at, bits);
            }
        }
        let evidence = |held: &Held| held.values().sum::<f32>();
        shapes
            .retain(|_, held| evidence(held) >= ENOUGH + if held.len() == 1 { ALONE } else { 0.0 });
        let mut totals: BTreeMap<u32, Vec<(&Shape, &Held)>> = BTreeMap::new();
        for (shape, held) in &shapes {
            totals.entry(shape.0).or_default().push((shape, held));
        }
        for (total, mut ways) in totals {
            ways.sort_by(|a, b| evidence(b.1).total_cmp(&evidence(a.1)));
            let mut fails: Vec<Broken> = Vec::new();
            for (&at, line) in &lines {
                let Some(&value) = line.get(&total).filter(|value| **value != 0) else {
                    continue;
                };
                let place = |i: u32| if down { (i, at) } else { (at, i) };
                let own = ways.iter().find(|(_, held)| held.contains_key(&at));
                let (shape, held) = *own.unwrap_or(&ways[0]);
                let known = shape
                    .1
                    .iter()
                    .filter_map(|(i, sign)| Some((*i, *line.get(i)?, i128::from(*sign))));
                let known: Vec<(u32, i128, i128)> = known.collect();
                if known.iter().filter(|(_, value, _)| *value != 0).count() < 2 {
                    continue;
                }
                let off = value
                    - known
                        .iter()
                        .map(|(_, value, sign)| value * sign)
                        .sum::<i128>();
                let cells = || {
                    let terms = known.iter().map(|(i, _, _)| place(*i));
                    std::iter::once(place(total)).chain(terms)
                };
                // The total or a term may follow another convention for signs.
                if known
                    .iter()
                    .any(|(_, value, _)| off != 0 && off.abs() == 2 * value.abs())
                {
                    continue;
                }
                if off == 0 || off == 2 * value {
                    out.proved.extend(cells());
                    continue;
                }
                if resigned(&known, value) {
                    continue;
                }
                // Each rounded number is off by half a unit at most.
                let rounded = (known.len() as i128 + 1) / 2 * grid.unit(cells());
                let blank = known.len() < shape.1.len();
                let other = line
                    .values()
                    .any(|value| *value != 0 && value.abs() == off.abs());
                if off.abs() > rounded && !blank && !other {
                    fails.push(Broken {
                        down,
                        line: at,
                        shape: shape.clone(),
                        off,
                        bits: evidence(held),
                    });
                }
            }
            for broken in fails.iter() {
                out.fails.push(broken.clone());
                let same = fails
                    .iter()
                    .filter(|other| other.shape == broken.shape)
                    .count();
                let held = shapes[&broken.shape].len();
                let plain = broken.shape.1.iter().all(|(_, sign)| *sign > 0);
                if held > 1 && 2 * same <= held
                    || held == 1 && same == 1 && plain && broken.bits >= CERTAIN
                {
                    suspects.push(Broken {
                        shape: broken.shape.clone(),
                        ..*broken
                    });
                }
            }
        }
    }
    // Prices beside numbers of pieces have no such sum. An error needs a reading
    // that would put it right.
    out.crossing = crossing(grid, &suspects);
    out.broken = suspects;
    let crossing = &out.crossing;
    out.broken.retain(|broken| {
        if broken.asks(grid).any(|ask| crossing.contains(&ask)) {
            return true;
        }
        let total = broken.cell(broken.shape.0);
        let size = grid.values[&total] / grid.unit(std::iter::once(total));
        let size = size.unsigned_abs().to_string().len();
        // For short numbers one digit explains anything.
        let ways = 72 * size * (broken.shape.1.len() + 1);
        let telling = 10f64.powi(size as i32) > ways as f64;
        telling && !readings(grid, broken).is_empty()
    });
    // Read from its other end, a sum of a few amounts is found once more.
    let mut told: BTreeSet<BTreeSet<Place>> = BTreeSet::new();
    out.broken.retain(|broken| {
        let terms = broken.shape.1.iter().map(|(at, _)| broken.cell(*at));
        told.insert(terms.chain([broken.cell(broken.shape.0)]).collect())
    });
    out
}

impl Broken {
    fn cell(&self, at: u32) -> Place {
        if self.down {
            (at, self.line)
        } else {
            (self.line, at)
        }
    }

    /// The value that each amount of the sum would need for it to come out.
    fn asks(&self, grid: &Grid) -> impl Iterator<Item = (Place, i128)> {
        let terms = self
            .shape
            .1
            .iter()
            .map(|(at, sign)| (*at, i128::from(*sign)));
        std::iter::once((self.shape.0, -1))
            .chain(terms)
            .filter_map(|(at, sign)| {
                let cell = self.cell(at);
                let value = grid.values.get(&cell)?;
                Some((cell, value + sign * self.off))
            })
    }
}

/// A wrong amount breaks the sum of its column and that of its row, and both
/// ask for the same value in its place.
fn crossing(grid: &Grid, suspects: &[Broken]) -> BTreeSet<(Place, i128)> {
    let asked = |down: bool| -> BTreeSet<(Place, i128)> {
        let suspects = suspects.iter().filter(|broken| broken.down == down);
        suspects.flat_map(|broken| broken.asks(grid)).collect()
    };
    asked(true).intersection(&asked(false)).copied().collect()
}

/// The amounts of a broken sum that make it come out if one digit is another,
/// is missing or too many, if two change places, or if the separator is another.
fn readings(grid: &Grid, broken: &Broken) -> Vec<(Place, i128)> {
    let mut out = Vec::new();
    for (cell, want) in broken.asks(grid) {
        let (value, printed) = (grid.values[&cell], grid.printed[&cell]);
        if printed.nil || want == 0 || (want < 0) != (value < 0) {
            continue;
        }
        let digits = |value: i128| value.unsigned_abs().to_string().into_bytes();
        let (one, two) = (digits(value), digits(want));
        let trimmed = |digits: &[u8]| {
            let end = digits.iter().rposition(|d| *d != b'0').map_or(0, |i| i + 1);
            digits[..end].to_vec()
        };
        if one_edit(&one, &two) || trimmed(&one) == trimmed(&two) {
            out.push((cell, want));
        }
    }
    out
}

fn one_edit(one: &[u8], two: &[u8]) -> bool {
    let (long, short) = if one.len() >= two.len() {
        (one, two)
    } else {
        (two, one)
    };
    let same = long.iter().zip(short).take_while(|(a, b)| a == b).count();
    match long.len() - short.len() {
        0 if same == long.len() => false,
        0 => {
            long[same + 1..] == short[same + 1..]
                || long.len() > same + 1
                    && long[same] == short[same + 1]
                    && long[same + 1] == short[same]
                    && long[same + 2..] == short[same + 2..]
        }
        1 => long[same + 1..] == short[same..],
        _ => false,
    }
}

/// The amounts of a table and what its sums say. Nothing for one with few amounts.
fn reading(cells: &[Cell]) -> Option<(Found, Grid)> {
    let ambiguous = cells.iter().any(|cell| cell.text.contains(','));
    let read = |style: Style| {
        let grid = Grid::new(cells, style);
        (grid.printed.len() >= FEW).then(|| (check(&grid), grid))
    };
    let first = read(Style::Point);
    let second = ambiguous.then(|| read(Style::Comma)).flatten();
    // The reading of points and commas that more numbers obey is the right one.
    match (first, second) {
        (Some(first), Some(second))
            if second.0.proved.len() > first.0.proved.len()
                && second.0.broken.len() <= first.0.broken.len() =>
        {
            Some(second)
        }
        (first, second) => first.or(second),
    }
}

/// The sums of one table. Nothing for a table with few amounts.
pub fn sums(id: &str, cells: &[Cell]) -> Option<TableSums> {
    let (found, grid) = reading(cells)?;
    let mut votes: BTreeMap<(Place, i128), usize> = BTreeMap::new();
    for reading in found
        .broken
        .iter()
        .flat_map(|broken| readings(&grid, broken))
    {
        *votes.entry(reading).or_default() += 1;
    }
    if !found.crossing.is_empty() {
        votes = found.crossing.iter().map(|ask| (*ask, 1)).collect();
    }
    let top = votes.values().copied().max().unwrap_or(0);
    let mut best = votes.iter().filter(|(_, count)| **count == top);
    let likely = best
        .next()
        .filter(|_| best.next().is_none())
        .map(|(it, _)| *it);
    let square = |(row, col): Place| [row, col];
    let broken = found.broken.iter().map(|broken| BrokenSum {
        total: square(broken.cell(broken.shape.0)),
        terms: broken
            .shape
            .1
            .iter()
            .map(|(at, sign)| SumTerm {
                cell: square(broken.cell(*at)),
                less: *sign < 0,
            })
            .collect(),
        off: grid.decimal(broken.off, grid.places),
        likely: likely
            .filter(|reading| {
                broken.asks(&grid).any(|ask| ask == *reading)
                    && (found.crossing.contains(reading)
                        || readings(&grid, broken).contains(reading))
            })
            .map(|(cell, value)| OtherReading {
                cell: square(cell),
                value: grid.decimal(value, grid.printed[&cell].places),
            }),
    });
    Some(TableSums {
        table: id.to_owned(),
        amounts: grid.printed.len() as u32,
        broken: broken.collect(),
        proved: found.proved.into_iter().map(square).collect(),
        settled: Vec::new(),
    })
}

impl Document {
    /// The pages with a sum that does not come out.
    pub fn broken_sum_pages(&self) -> Vec<u32> {
        let broken: BTreeSet<&str> = self
            .sums
            .iter()
            .filter(|sums| !sums.broken.is_empty())
            .map(|sums| sums.table.as_str())
            .collect();
        let tables = self.elements.iter();
        let tables = tables.filter(|e| broken.contains(e.id.as_str()));
        let pages: BTreeSet<u32> = tables.map(|e| e.page).collect();
        pages.into_iter().collect()
    }
}

/// Finds the sums of all tables, and has a page with a broken one looked at.
pub fn prove(document: &mut Document) {
    let tables = document.elements.iter().filter(|e| e.role == Role::Table);
    let found = tables.filter_map(|e| Some((e.page, sums(&e.id, &e.cells)?)));
    let found: Vec<(u32, TableSums)> = found.collect();
    for (page, sums) in &found {
        if !sums.broken.is_empty() {
            question(document, *page, BROKEN);
        }
    }
    document.sums = found.into_iter().map(|(_, sums)| sums).collect();
}

/// Has a page looked at for a reason.
fn question(document: &mut Document, page: u32, reason: &str) {
    let Some(at) = document.routing.iter().position(|r| r.page == page) else {
        return;
    };
    match document.routing[at].tier {
        Tier::Ocr | Tier::Vision => document.routing[at].reasons.push(reason.to_owned()),
        _ => document.doubt(at, reason.to_owned()),
    }
}

/// Says which amounts of the tables were settled by [`settle`].
pub(super) fn note(document: &mut Document, input: &DocumentInput) {
    let pages: HashMap<u32, &PageInput> =
        input.pages.iter().map(|page| (page.number, page)).collect();
    let mut settled = BTreeSet::new();
    for table in document.elements.iter().filter(|e| e.role == Role::Table) {
        let Some(page) = pages.get(&table.page) else {
            continue;
        };
        let Some(sums) = document.sums.iter_mut().find(|sums| sums.table == table.id) else {
            continue;
        };
        for cell in &table.cells {
            let words = cell
                .words
                .iter()
                .filter_map(|i| page.words.get(*i as usize));
            if words.clone().any(|word| word.misread.is_some()) {
                let read = words.map(|word| word.misread.as_ref().unwrap_or(&word.text).as_str());
                sums.settled.push(Settled {
                    cell: [cell.row, cell.col],
                    read: read.collect::<Vec<_>>().join(" "),
                });
            }
        }
        if !sums.settled.is_empty() {
            settled.insert(table.page);
        }
    }
    for page in settled {
        question(document, page, SETTLED);
    }
}

const SETTLED: &str = "the sums of a table settled a digit that was hard to read";
const BROKEN: &str = "a sum in a table does not come out: check its amounts against the page";

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Vec<Cell> {
        let mut cells = Vec::new();
        for (row, texts) in rows.iter().enumerate() {
            for (col, text) in texts.iter().enumerate() {
                cells.push(Cell {
                    row: row as u32,
                    col: col as u32,
                    rowspan: 1,
                    colspan: 1,
                    header: row == 0,
                    text: (*text).to_owned(),
                    bbox: super::super::Rect::default(),
                    words: Vec::new(),
                    spans: Vec::new(),
                });
            }
        }
        cells
    }

    #[test]
    fn a_misread_digit_breaks_the_sum_that_the_other_year_keeps() {
        let rows = |tax: &'static str| {
            table(&[
                &["", "2024", "2023"],
                &["Sales", "$ 48,216", "$ 41,907"],
                &["Services", "7,385", "6,148"],
                &["Total revenue", "55,601", "48,055"],
                &["Cost of sales", "(31,274)", "(28,916)"],
                &["Tax", tax, "(4,127)"],
                &["Net income", "$ 19,138", "$ 15,012"],
            ])
        };
        let sound = sums("t", &rows("(5,189)")).unwrap();
        assert_eq!((sound.amounts, sound.proved.len()), (12, 12));
        assert!(sound.broken.is_empty());

        let misread = sums("t", &rows("(5,139)")).unwrap();
        assert_eq!(misread.proved.len(), 9);
        assert!(!misread.proved.contains(&[5, 1]));
        let broken = &misread.broken[0];
        assert_eq!((broken.total, broken.off.as_str()), ([6, 1], "-50"));
    }

    #[test]
    fn a_wrong_total_is_found_where_its_column_and_its_row_cross() {
        let found = table(&[
            &["Fund", "Opening", "Additions", "Closing"],
            &["Unrestricted", "355,159.89", "100.00", "355,259.89"],
            &["Building", "33,500.00", "2,410.00", "35,910.00"],
            &["Budget", "5,000.00", "", "5,000.00"],
            &["Education", "3,100.00", "75.50", "3,175.50"],
            &["Total", "395,809.89", "2,585.50", "399,345.39"],
        ]);
        let broken = sums("t", &found).unwrap().broken;
        assert_eq!(broken.len(), 2);
        for sum in &broken {
            let likely = sum.likely.as_ref().unwrap();
            assert_eq!((likely.cell, likely.value.as_str()), ([5, 1], "396759.89"));
        }
    }

    #[test]
    fn numbers_that_do_not_add_up_prove_nothing() {
        let lengths = table(&[
            &["Size", "Length", "Width", "Load"],
            &["M6", "18.4", "9.7", "1,250"],
            &["M8", "24.9", "12.2", "2,310"],
            &["M10", "31.3", "16.8", "3,775"],
            &["M12", "37.6", "19.1", "5,420"],
        ]);
        let found = sums("t", &lengths).unwrap();
        assert_eq!((found.proved.len(), found.broken.len()), (0, 0));

        // In each column 10854 - 10826 + 10826 = 10854 comes out by itself.
        let row = |by: &'static str, a, b, c| [by, a, b, c];
        let tide = [
            row("Day", "H", "O", "L"),
            row("3", "10854", "10995", "8295"),
            row("4", "10826", "10967", "8239"),
            row("5", "10826", "10967", "8239"),
            row("6", "10854", "10995", "8295"),
            row("7", "10939", "11023", "8352"),
        ];
        let tide: Vec<&[&str]> = tide.iter().map(|row| &row[..]).collect();
        let found = sums("t", &table(&tide)).unwrap();
        assert_eq!((found.proved.len(), found.broken.len()), (0, 0));
    }

    #[test]
    fn a_decimal_comma_is_found_by_the_sums() {
        let bill = table(&[
            &["Artikel", "Netto", "Steuer", "Brutto"],
            &["Montage", "1.284,50", "244,06", "1.528,56"],
            &["Material", "873,25", "165,92", "1.039,17"],
            &["Summe", "2.157,75", "409,98", "2.567,73"],
        ]);
        let found = sums("t", &bill).unwrap();
        assert_eq!((found.proved.len(), found.broken.len()), (9, 0));
    }
}
