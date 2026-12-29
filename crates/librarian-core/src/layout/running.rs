//! Lines that run over the pages of a document: the same words at the same
//! distance from the upper or the lower edge, or the same words around a number
//! that counts the pages. One page alone cannot show them.
use super::reconstruct::{in_flow, numeral};
use super::text::{DocStats, word_baseline, word_size};
use super::{Element, Origin, PageInput, Rect, Role, Word};
use std::collections::HashMap;

/// A head or a foot ends within this share of the page.
const REACH: f32 = 0.25;
/// Pages before and after a page that can confirm its lines.
const NEAR: usize = 12;
/// Type of this many times the size of the text is that of a title.
const LARGE: f32 = 1.25;

/// This many other lines that begin at one place stand at a margin of the text.
const TEXTUAL: usize = 3;

/// A piece of a head or a foot.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub words: Vec<u32>,
    pub foot: bool,
    /// Little more than the number of the page.
    pub counter: bool,
}

/// Words that stand together on one line.
struct Unit {
    words: Vec<u32>,
    text: String,
    /// The text with a sign for every number.
    shape: String,
    numbers: Vec<i64>,
    letters: usize,
    left: f32,
    right: f32,
    size: f32,
    recognized: bool,
}

struct Row {
    units: Vec<Unit>,
    baseline: f32,
    top: f32,
    bottom: f32,
}

struct Sheet<'a> {
    page: &'a PageInput,
    rows: Vec<Row>,
    /// The letters of the page without spaces.
    letters: String,
    /// Where the lines of the page begin.
    lefts: Vec<f32>,
}

/// How a line of another page confirms one of this page.
#[derive(Clone, Copy, PartialEq)]
enum Echo {
    Same,
    Counts,
}

impl Unit {
    fn new(page: &PageInput, words: Vec<u32>) -> Self {
        let of = |id: &u32| &page.words[*id as usize];
        let pieces: Vec<&str> = words.iter().map(|id| of(id).text.as_str()).collect();
        let text = pieces.join(" ").to_lowercase();
        let (mut shape, mut numbers) = (String::new(), Vec::new());
        if let Some((true, value)) = numeral(&text) {
            shape.push_str("#r");
            numbers.push(value);
        } else {
            for run in text
                .as_bytes()
                .chunk_by(|a, b| a.is_ascii_digit() == b.is_ascii_digit())
            {
                let run = std::str::from_utf8(run).unwrap_or_default();
                match run.parse::<i64>() {
                    Ok(value)
                        if run.len() <= 15 && run.starts_with(|c: char| c.is_ascii_digit()) =>
                    {
                        shape.push('#');
                        numbers.push(value);
                    }
                    _ => shape.push_str(run),
                }
            }
        }
        let mut sizes: Vec<f32> = words.iter().map(|id| word_size(of(id))).collect();
        Self {
            letters: text.chars().filter(|c| c.is_alphabetic()).count(),
            left: words
                .iter()
                .map(|id| of(id).bbox.x)
                .fold(f32::MAX, f32::min),
            right: (words.iter())
                .map(|id| of(id).bbox.right())
                .fold(f32::MIN, f32::max),
            size: super::geom::median(&mut sizes).max(1.0),
            recognized: words.iter().any(|id| of(id).origin == Origin::Ocr),
            words,
            text,
            shape,
            numbers,
        }
    }

    fn blank(&self) -> bool {
        self.letters == 0 && self.numbers.is_empty()
    }

    fn spelled(&self) -> String {
        self.text.chars().filter(|c| c.is_alphabetic()).collect()
    }

    /// "(in thousands)" says something about what follows.
    fn bracketed(&self) -> bool {
        self.text.starts_with(['(', '（']) && self.text.ends_with([')', '）'])
    }

    /// "6." counts a section, not a page.
    fn enumerates(&self) -> bool {
        self.letters == 0 && self.text.ends_with(['.', ')']) && !self.text.starts_with('(')
    }

    /// `ahead` is the number of pages from this unit to the other.
    fn echo(&self, other: &Self, ahead: i64, widths: (f32, f32)) -> Option<Echo> {
        let slack = if self.recognized { 0.25 } else { 0.08 };
        if (self.size - other.size).abs() > slack * self.size {
            return None;
        }
        let near = |a: f32, b: f32| (a - b).abs() <= 0.8 * self.size;
        let middle = |unit: &Self, width: f32| (unit.left + unit.right) / (2.0 * width.max(1.0));
        let placed = near(self.left, other.left)
            || near(self.right, other.right)
            || near(self.left + self.right, other.left + other.right)
            // On an upright sheet and on one laid across.
            || (middle(self, widths.0) - middle(other, widths.1)).abs() <= 0.02
            // On the outer side of a left and of a right page.
            || near(self.left, widths.1 - other.right)
            || near(self.right, widths.0 - other.left);
        if self.text == other.text {
            return (self.letters >= 2 && (placed || self.letters >= 8)).then_some(Echo::Same);
        }
        let mut steps = self.numbers.iter().zip(&other.numbers);
        let counts = self.shape == other.shape
            && self.numbers.len() == other.numbers.len()
            && steps.all(|(a, b)| a == b || b - a == ahead);
        (counts && placed).then_some(Echo::Counts)
    }
}

impl Row {
    fn size(&self) -> f32 {
        self.units.iter().map(|unit| unit.size).fold(0.0, f32::max)
    }

    fn letters(&self) -> usize {
        self.units.iter().map(|unit| unit.letters).sum()
    }
}

impl<'a> Sheet<'a> {
    fn cut(page: &'a PageInput) -> Self {
        let flowing = in_flow(page);
        let mut ids: Vec<u32> = (0..page.words.len() as u32)
            .filter(|id| flowing(&page.words[*id as usize]))
            .collect();
        let of = |id: u32| -> &Word { &page.words[id as usize] };
        ids.sort_by(|a, b| word_baseline(of(*a)).total_cmp(&word_baseline(of(*b))));
        let mut lines: Vec<(f32, Vec<u32>)> = Vec::new();
        for id in ids {
            let baseline = word_baseline(of(id));
            match lines.last_mut() {
                Some((anchor, words)) if baseline - *anchor <= 0.3 * word_size(of(id)) => {
                    words.push(id);
                }
                _ => lines.push((baseline, vec![id])),
            }
        }
        let rows = lines.into_iter().map(|(baseline, mut words)| {
            words.sort_by(|a, b| of(*a).bbox.x.total_cmp(&of(*b).bbox.x));
            let parts = words.chunk_by(|a, b| {
                let em = word_size(of(*a)).max(word_size(of(*b)));
                of(*b).bbox.x - of(*a).bbox.right() <= 1.8 * em
            });
            Row {
                units: parts.map(|part| Unit::new(page, part.to_vec())).collect(),
                baseline,
                top: words
                    .iter()
                    .map(|id| of(*id).bbox.y)
                    .fold(f32::MAX, f32::min),
                bottom: (words.iter())
                    .map(|id| of(*id).bbox.bottom())
                    .fold(f32::MIN, f32::max),
            }
        });
        let rows: Vec<Row> = rows.collect();
        let units = rows.iter().flat_map(|row| &row.units);
        Self {
            page,
            letters: units.map(Unit::spelled).collect(),
            lefts: rows.iter().map(|row| row.units[0].left).collect(),
            rows,
        }
    }

    /// The rows from the edge inwards.
    fn inwards(&self, foot: bool) -> Vec<&Row> {
        let mut rows: Vec<&Row> = self.rows.iter().collect();
        if foot {
            rows.reverse();
        }
        rows
    }

    fn distance(&self, row: &Row, foot: bool) -> f32 {
        if foot {
            self.page.height - row.baseline
        } else {
            row.baseline
        }
    }

    fn at(&self, distance: f32, slack: f32, foot: bool) -> impl Iterator<Item = &Row> {
        let place = if foot {
            self.page.height - distance
        } else {
            distance
        };
        let from = self
            .rows
            .partition_point(|row| row.baseline < place - slack);
        (self.rows[from..].iter()).take_while(move |row| row.baseline <= place + slack)
    }

    /// Whether most of the inner part of the page is printed on the other as well:
    /// two copies of a form, whose labels are no page heads.
    fn copies(&self, other: &Self) -> bool {
        let inner = |row: &&Row| {
            let share = row.baseline / self.page.height.max(1.0);
            (REACH..1.0 - REACH).contains(&share) && row.letters() >= 2
        };
        let rows: Vec<&Row> = self.rows.iter().filter(inner).collect();
        let same = |row: &&&Row| {
            let mut found = other.at(row.baseline, 0.5 * row.size(), false);
            found
                .any(|twin| (row.units.iter()).any(|a| twin.units.iter().any(|b| a.text == b.text)))
        };
        rows.len() >= 5 && 2 * rows.iter().filter(same).count() > rows.len()
    }
}

/// Whether some rows belong to the table next to them, which goes on over the
/// pages: the names of its columns, or its last row.
fn names_columns(names: &[&Row], inner: &[&Row]) -> bool {
    let mut columns: Vec<(f32, f32)> = Vec::new();
    for unit in names.iter().flat_map(|row| &row.units) {
        let meets = |column: &&mut (f32, f32)| column.0 < unit.right && unit.left < column.1;
        match columns.iter_mut().find(meets) {
            Some(column) => *column = (column.0.min(unit.left), column.1.max(unit.right)),
            None => columns.push((unit.left, unit.right)),
        }
    }
    let records: Vec<&&Row> = inner
        .iter()
        .take(8)
        .filter(|row| row.units.len() >= 2)
        .collect();
    let entries = || records.iter().flat_map(|row| &row.units);
    let filled = |column: &&(f32, f32)| {
        let under = entries().filter(|unit| unit.left < column.1 && column.0 < unit.right);
        under.count() >= 2
    };
    columns.len() >= 3
        && records.len() >= 2
        && 5 * columns.iter().filter(filled).count() >= 3 * columns.len()
}

/// What the other pages say about a unit.
#[derive(Clone, Copy, PartialEq)]
enum Run {
    No,
    /// One more page has it: enough beside a unit that runs.
    Once,
    Same,
    Counts,
}

/// How many pages near a page have one of its units at the same place.
#[derive(Default)]
struct Tally {
    same: usize,
    counts: usize,
    /// No page before this one has it.
    first: bool,
}

struct Finder<'a, 'b> {
    sheets: &'a [Sheet<'b>],
    stats: &'a DocStats,
}

impl Finder<'_, '_> {
    /// The pages that a page is compared with.
    fn near(&self, at: usize) -> std::ops::Range<usize> {
        at.saturating_sub(NEAR)..(at + NEAR + 1).min(self.sheets.len())
    }

    fn tally(&self, at: usize, row: &Row, unit: &Unit, foot: bool) -> Tally {
        let sheet = &self.sheets[at];
        let distance = sheet.distance(row, foot);
        let slack = if unit.recognized { 1.2 } else { 0.5 } * unit.size;
        let mut tally = Tally {
            first: true,
            ..Tally::default()
        };
        for other in self.near(at).filter(|other| *other != at) {
            let page = &self.sheets[other];
            let widths = (sheet.page.width, page.page.width);
            let ahead = other as i64 - at as i64;
            let echoes = page
                .at(distance, slack, foot)
                .flat_map(|row| &row.units)
                .filter_map(|twin| unit.echo(twin, ahead, widths));
            let mut echoes: Vec<Echo> = echoes.collect();
            echoes.sort_by_key(|echo| *echo == Echo::Counts);
            match echoes.first() {
                Some(Echo::Same) => {
                    tally.same += 1;
                    tally.first &= other > at;
                }
                Some(Echo::Counts) => tally.counts += 1,
                None => {}
            }
        }
        tally
    }

    /// Whether the letters of a unit stand on a page before or a second time on its own.
    fn stated(&self, at: usize, unit: &Unit) -> bool {
        let letters = unit.spelled();
        let before = &self.sheets[..at];
        before.iter().any(|sheet| sheet.letters.contains(&letters))
            || self.sheets[at].letters.matches(&letters).count() >= 2
    }

    /// `values` says that something in the row is on no other page.
    fn runs(&self, at: usize, unit: &Unit, tally: &Tally, values: bool, foot: bool) -> Run {
        let sheet = &self.sheets[at];
        let body = self.stats.body.max(1.0);
        let pages = self.near(at).len() - 1;
        let large = unit.size >= LARGE * body;
        // What looks like text needs more than two pages in many: the labels of a
        // form or the unit of a table can recur as well.
        let level = |left: &&f32| (**left - unit.left).abs() <= 0.5 * unit.size;
        let textual =
            unit.size >= 0.95 * body && sheet.lefts.iter().filter(level).count() > TEXTUAL;
        let firm = large || values || unit.bracketed() || (!foot && textual);
        let enough = |found: usize, firm: bool| match pages {
            0 => false,
            1 => found == 1 && !large,
            _ => found >= 2 && (!firm || 2 * found >= pages),
        };
        // Every page may open with the next exercise or article.
        let heading = !foot && (unit.enumerates() || unit.size > 1.1 * body && unit.letters > 0);
        if enough(tally.counts, large) && !heading {
            return Run::Counts;
        }
        // A title that stands only in the heads of its pages is kept once.
        if !foot && tally.first && at > 0 && unit.letters >= 4 && !self.stated(at, unit) {
            return Run::No;
        }
        if enough(tally.same, firm) {
            Run::Same
        } else if tally.same > 0 && !firm {
            Run::Once
        } else {
            Run::No
        }
    }

    /// From line to line, measured by the usual step of the document.
    fn step(&self, one: &Row, other: &Row) -> f32 {
        let em = one.size().max(other.size());
        (one.baseline - other.baseline).abs() / (self.stats.pitch * em).max(1.0)
    }

    /// Whether the text begins behind this row, and not in it.
    fn ends(&self, sheet: &Sheet, rows: &[&Row], at: usize) -> bool {
        let row = rows[at];
        // The last line of the page may still be the last row of a table.
        let next = rows.get(at + 1).unwrap_or(&row);
        let (upper, lower) = if next.baseline > row.baseline {
            (row, *next)
        } else {
            (*next, row)
        };
        // A drawn column that goes on belongs to a table, and so does its name.
        let columns = |row: &Row| -> Vec<f32> {
            let middle = 0.5 * (row.top + row.bottom);
            let crossing = sheet
                .page
                .rules
                .iter()
                .filter(|rule| rule.w <= 1.5 && (rule.y..=rule.bottom()).contains(&middle));
            crossing.map(|rule| rule.x).collect()
        };
        let edges = |of: fn(f32, f32) -> f32, side: fn(&Unit) -> f32| {
            let units = row.units.iter().chain(&next.units);
            units.map(side).reduce(of).unwrap_or_default()
        };
        let (left, right) = (edges(f32::min, |u| u.left), edges(f32::max, |u| u.right));
        let further = columns(next);
        if (columns(row).iter()).any(|x| {
            (left..right).contains(x) && further.iter().any(|other| (x - other).abs() <= 1.5)
        }) {
            return false;
        }
        if at + 1 == rows.len() {
            return true;
        }
        // The number of the page may follow the text at once.
        let least = match row.units.as_slice() {
            [unit] if unit.letters == 0 => 0.0,
            [unit] if unit.letters <= 12 => 1.1,
            _ => 1.45,
        };
        if self.step(row, next) >= least {
            return true;
        }
        let ruled = || {
            sheet.page.rules.iter().any(|rule| {
                rule.h <= 1.5
                    && rule.w >= 0.3 * sheet.page.width
                    && (upper.baseline..=lower.top.max(upper.bottom) + 1.0).contains(&rule.y)
            })
        };
        row.units.len() <= 2 && (row.size() <= 0.9 * next.size() || ruled())
    }

    fn band(&self, at: usize, foot: bool, copy: bool) -> Vec<Line> {
        let sheet = &self.sheets[at];
        let body = self.stats.body.max(1.0);
        let height = sheet.page.height.max(1.0);
        let rows = sheet.inwards(foot);
        let reach = if copy { 0.1 } else { REACH } * height;
        let mut found: Vec<Vec<Run>> = Vec::new();
        let (mut before, mut end) = (0, 0);
        for (index, row) in rows.iter().enumerate() {
            if sheet.distance(row, foot) > reach {
                break;
            }
            let tallies = row.units.iter().map(|unit| self.tally(at, row, unit, foot));
            let tallies: Vec<Tally> = tallies.collect();
            let units = || row.units.iter().zip(&tallies);
            let values =
                units().any(|(unit, tally)| !unit.blank() && tally.same + tally.counts == 0);
            let runs: Vec<Run> = units()
                .map(|(unit, tally)| self.runs(at, unit, tally, values, foot))
                .map(|run| {
                    if copy && run != Run::Counts {
                        Run::No
                    } else {
                        run
                    }
                })
                .collect();
            let blank = row.units.iter().all(Unit::blank);
            let certain = |run: &Run| matches!(run, Run::Same | Run::Counts);
            let any = runs.iter().any(certain);
            // Words that no other page repeats are never set aside.
            let own = |(unit, run): (&Unit, &Run)| *run == Run::No && !unit.blank();
            let own = row.units.iter().zip(&runs).any(own);
            found.push(runs);
            if blank {
                continue;
            }
            if !any {
                break;
            }
            if self.ends(sheet, &rows, index) {
                (before, end) = (end, index + 1);
            }
            if own {
                break;
            }
        }
        if end > 0
            && let Some(next) = rows.get(end)
            && self.step(rows[end - 1], next) < 2.2
            && names_columns(&rows[before..end], &rows[end..])
        {
            end = before;
        }
        let band = &rows[..end];
        // The first page names the sender once, with address and account.
        if at == 0 && !copy {
            let digits = band.iter().flat_map(|row| &row.units);
            let digits: usize = digits.map(|unit| unit.numbers.len()).sum();
            let deep = band.last().is_some_and(|row| {
                sheet.distance(row, foot) > 0.07 * height || row.size() >= 0.95 * body
            });
            if (foot && band.len() >= 2 && digits >= 3) || (!foot && (band.len() >= 2 || deep)) {
                return Vec::new();
            }
        }
        let mut lines = Vec::new();
        for (row, runs) in band.iter().zip(&found) {
            for (unit, run) in row.units.iter().zip(runs) {
                if *run == Run::No && !unit.blank() {
                    continue;
                }
                let words = unit.text.split_whitespace();
                let named = words
                    .filter(|word| word.contains(char::is_alphabetic))
                    .count();
                lines.push(Line {
                    words: unit.words.clone(),
                    foot,
                    counter: *run == Run::Counts && named <= 2 && unit.letters <= 12,
                });
            }
        }
        lines
    }
}

/// The running lines of every page by its number.
pub(crate) fn find(pages: &[&PageInput], stats: &DocStats) -> HashMap<u32, Vec<Line>> {
    if pages.len() < 2 {
        return HashMap::new();
    }
    let sheets: Vec<Sheet> = pages.iter().map(|page| Sheet::cut(page)).collect();
    let finder = Finder {
        sheets: &sheets,
        stats,
    };
    let mut all = HashMap::new();
    for (at, sheet) in sheets.iter().enumerate() {
        let near = sheets.iter().enumerate();
        let mut near = near.skip(at.saturating_sub(2)).take(5);
        let copy = near.any(|(other, page)| other != at && sheet.copies(page));
        let mut lines = finder.band(at, false, copy);
        let foot = finder.band(at, true, copy);
        lines.extend(foot.into_iter().filter(|line| {
            // A page with little else can be reached from both edges.
            !line.words.is_empty()
        }));
        let mut seen = std::collections::HashSet::new();
        lines.retain(|line| line.words.iter().all(|id| seen.insert(*id)));
        if !lines.is_empty() {
            all.insert(sheet.page.number, lines);
        }
    }
    all
}

/// Marks a picture that earlier pages show at the same place: a logo in the head
/// or the foot, or the background of most pages. Only what the file stores as the
/// same picture counts. The first one is kept as it is.
pub(super) fn pictures(pages: &[&PageInput], elements: &mut [Element]) {
    let sheets: HashMap<u32, &PageInput> = pages.iter().map(|page| (page.number, *page)).collect();
    // The elements of each picture, by the places at which it stands.
    type Places = Vec<(Rect, Vec<usize>)>;
    let mut kinds: HashMap<(Vec<u32>, String), Places> = HashMap::new();
    for (at, element) in elements.iter().enumerate() {
        let Some(page) = sheets.get(&element.page) else {
            continue;
        };
        if element.role != Role::Picture || element.chart.is_some() {
            continue;
        }
        let place = element.bbox;
        let mut seals: Vec<u32> = Vec::new();
        for (index, image) in page.images.iter().enumerate() {
            if place.contains_center(image) {
                seals.extend(page.seals.get(index));
            }
        }
        let shown = page.images.iter().filter(|r| place.contains_center(r));
        if seals.len() < shown.count() {
            continue;
        }
        seals.sort_unstable();
        let near = |a: f32, b: f32| (a - b).abs() <= SAME;
        let places = kinds.entry((seals, element.text.clone())).or_default();
        let known = places.iter_mut().find(|(other, _)| {
            near(other.x, place.x)
                && near(other.y, place.y)
                && near(other.w, place.w)
                && near(other.h, place.h)
        });
        match known {
            Some((_, found)) => found.push(at),
            None => places.push((place, vec![at])),
        }
    }
    for (place, found) in kinds.into_values().flatten() {
        let height = sheets[&elements[found[0]].page].height;
        let margin = place.bottom() <= 0.2 * height || place.y >= 0.8 * height;
        if found.len() >= 3 && (margin || 2 * found.len() >= pages.len()) {
            for &at in &found[1..] {
                elements[at].repeated = true;
            }
        }
    }
}

/// So far, in points, the same picture may stand from its place on another page.
const SAME: f32 = 1.5;
