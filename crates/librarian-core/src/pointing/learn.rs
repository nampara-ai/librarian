//! What corrected documents teach. Every true value is looked for on its page, and
//! the print that names it there is kept as a caption of its field. No weight
//! changes, so a person can read what was learned and nothing else is forgotten.
use super::{
    Report, Status,
    find::area,
    habits::Habits,
    rows::{self, Grid},
    shape::{Field, Kind},
    sheet::{Sheet, right},
    text,
    twin::Slot,
    value,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A document with the data that a person checked.
pub struct Example {
    pub layout: Vec<u8>,
    pub data: Value,
}

/// A caption that corrected documents gave to a field.
#[derive(Debug, Clone, PartialEq)]
pub struct Learned {
    pub caption: String,
    /// How far it is trusted, from 0 to 1.
    pub trust: f32,
}

pub(super) struct Page {
    pub sheets: Vec<Sheet>,
    pub grids: Vec<Grid>,
    pub habits: Habits,
}

/// Words of a caption that is worth keeping.
const LONG: usize = 16;
/// A value that stands in more places than this says nothing about its caption.
const PLACES: usize = 6;

fn plain(s: &str) -> String {
    let all = s.chars().filter(|c| c.is_alphanumeric());
    all.flat_map(char::to_lowercase).collect()
}

/// Whether print says what the data holds.
fn says(field: &Field, printed: &str, truth: &Value, habits: &Habits) -> bool {
    match truth {
        Value::String(t) => {
            let own = plain(printed);
            !own.is_empty()
                && (own == plain(t)
                    || matches!(field.kind, Kind::Date | Kind::Choice(_))
                        && value::meaning(field, printed, habits).as_ref() == Some(truth))
        }
        Value::Number(n) => {
            let read = value::amount(printed, habits.comma);
            printed.contains(|c: char| c.is_ascii_digit())
                && read
                    .zip(n.as_f64())
                    .is_some_and(|(a, b)| (a - b).abs() < 1e-6)
        }
        _ => false,
    }
}

/// The runs of words that say a value.
fn places(field: &Field, truth: &Value, page: &Page) -> Vec<(usize, usize, usize)> {
    let most = match truth {
        Value::String(t) => t.split_whitespace().count() + 3,
        _ => 2,
    };
    let mut out = Vec::new();
    for (at, sheet) in page.sheets.iter().enumerate() {
        for segment in &sheet.segments {
            let mut from = segment.words.start;
            while from < segment.words.end {
                let mut said = String::new();
                let mut end = None;
                for to in from..segment.words.end.min(from + most) {
                    if !said.is_empty() {
                        said.push(' ');
                    }
                    said.push_str(&sheet.words[to].text);
                    if says(field, &said, truth, &page.habits) {
                        end = Some(to + 1);
                    }
                }
                if let Some(end) = end {
                    out.push((at, from, end));
                }
                from = end.unwrap_or(from + 1);
            }
        }
    }
    out
}

fn said(sheet: &Sheet, words: impl Iterator<Item = usize>) -> Option<String> {
    let all: Vec<&str> = words.map(|w| sheet.words[w].text.as_str()).collect();
    let text = all.join(" ");
    let text = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '|' | '_'));
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    (letters >= 2 && all.len() <= LONG).then(|| text.to_owned())
}

/// The print that can name what stands in some words: what is before it in its
/// run, else the run to the left and the run above.
fn names(sheet: &Sheet, from: usize, end: usize) -> Vec<String> {
    let at = sheet.words[from].segment;
    let own = &sheet.segments[at];
    let start = (own.words.start..from)
        .rev()
        .skip(1)
        .find(|&w| sheet.words[w].colon)
        .map_or(own.words.start, |w| w + 1);
    if let Some(name) = said(sheet, start..from) {
        return vec![name];
    }
    let mut out = Vec::new();
    if at > sheet.lines[own.line].start {
        out.extend(said(sheet, sheet.segments[at - 1].words.clone()));
    }
    let words: Vec<usize> = (from..end).collect();
    if let Some(b) = area(sheet, &words) {
        let above = (own.line.saturating_sub(3)..own.line).rev().find_map(|l| {
            sheet.lines[l].clone().find(|&s| {
                let a = &sheet.segments[s].bbox;
                a.x < right(&b) && right(a) > b.x - own.size
            })
        });
        out.extend(above.and_then(|s| said(sheet, sheet.segments[s].words.clone())));
    }
    out
}

/// Where a corrected document holds its single values.
pub(super) fn slots(shape: &Field, data: &Value, page: &Page, report: &Report) -> Vec<Slot> {
    let Kind::Object(fields) = &shape.kind else {
        return vec![];
    };
    let (mut leaves, mut lists) = (vec![], vec![]);
    super::flatten(fields, "", &[], &mut leaves, &mut lists);
    let mut out = Vec::new();
    for (field, _, at) in &leaves {
        let Some(truth) = data.pointer(at).filter(|t| !t.is_null()) else {
            continue;
        };
        let given = report.fields.iter().find(|f| f.path == *at);
        let given = given.filter(|f| {
            f.status == Status::Found
                && report.data.pointer(at) == Some(truth)
                && !f.words.is_empty()
        });
        let own = given.and_then(|f| {
            let sheet = page.sheets.iter().position(|s| Some(s.number) == f.page)?;
            let all = page.sheets[sheet].words.iter().enumerate();
            let words = all
                .filter(|(_, w)| f.words.contains(&w.index))
                .map(|(i, _)| i);
            Some((sheet, words.collect::<Vec<_>>()))
        });
        let own = own.or_else(|| {
            let all = places(field, truth, page);
            let [(sheet, from, end)] = all[..] else {
                return None;
            };
            Some((sheet, (from..end).collect()))
        });
        if let Some((sheet, words)) = own.filter(|o| !o.1.is_empty()) {
            out.push(Slot {
                path: at.clone(),
                sheet,
                words,
            });
        }
    }
    out
}

/// How often a caption opens a run of words in a document.
fn printed(page: &Page, caption: &str) -> usize {
    let wanted = text::tokens(caption);
    let opens = |sheet: &Sheet| {
        let one = |s: &&super::sheet::Segment| {
            let mut own = Vec::new();
            for w in s.words.clone() {
                if own.len() >= wanted.len() {
                    break;
                }
                own.extend(text::tokens(&sheet.words[w].text));
            }
            own.starts_with(&wanted)
        };
        sheet.segments.iter().filter(one).count()
    };
    page.sheets.iter().map(opens).sum()
}

/// Votes for the captions of one field, by document.
#[derive(Default)]
struct Votes {
    /// Caption by its tokens: the print, and the sum over documents.
    by: BTreeMap<Vec<String>, (String, f32)>,
    documents: f32,
}

impl Votes {
    fn add(&mut self, mine: BTreeMap<Vec<String>, (String, f32)>) {
        if mine.is_empty() {
            return;
        }
        self.documents += 1.;
        for (key, (print, weight)) in mine {
            self.by.entry(key).or_insert((print, 0.)).1 += weight;
        }
    }

    fn kept(self) -> Vec<Learned> {
        // One document may be a coincidence. What most of them say is a caption.
        let least = (0.34 * self.documents).max(0.5);
        let mut all: Vec<(String, f32)> = self.by.into_values().filter(|v| v.1 >= least).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all.truncate(4);
        let trust = |votes: f32| (0.88 + 0.06 * votes).min(1.);
        let learned = |(caption, votes)| Learned {
            caption,
            trust: trust(votes),
        };
        all.into_iter().map(learned).collect()
    }
}

/// The captions that one document gives to a field, for the values it holds there.
fn heard(field: &Field, truths: &[&Value], page: &Page) -> BTreeMap<Vec<String>, (String, f32)> {
    let mut out: BTreeMap<Vec<String>, (String, f32)> = BTreeMap::new();
    let mut asked = 0.;
    for truth in truths.iter().filter(|t| !t.is_null()).take(12) {
        let all = places(field, truth, page);
        if all.is_empty() || all.len() > PLACES {
            continue;
        }
        asked += 1.;
        let mut mine: BTreeMap<Vec<String>, String> = BTreeMap::new();
        for (at, from, end) in all {
            for name in names(&page.sheets[at], from, end) {
                mine.entry(text::tokens(&name)).or_insert(name);
            }
        }
        for (key, name) in mine {
            out.entry(key).or_insert((name, 0.)).1 += 1.;
        }
    }
    let values = truths.len().max(1);
    out.retain(|key, _| !key.is_empty());
    for (name, votes) in out.values_mut() {
        // Total stands five times on the page and names the value once.
        let often = printed(page, name).max(1).div_ceil(values) as f32;
        *votes /= asked * often;
    }
    out
}

/// The header of the column that holds the values of a field.
fn headed(field: &Field, truths: &[&Value], page: &Page) -> Option<(String, f32)> {
    let truths: Vec<&&Value> = truths.iter().filter(|t| !t.is_null()).collect();
    let mut best: Option<(usize, String)> = None;
    for grid in &page.grids {
        let table = &grid.table;
        for column in table.columns.iter().filter(|c| !c.path.is_empty()) {
            let mut left = truths.clone();
            let mut hits = 0;
            for row in rows::body(table, table.header_rows) {
                let cell = rows::cell(row, column.col).map_or("", |c| c.text.trim());
                if cell.is_empty() {
                    continue;
                }
                if let Some(i) = left.iter().position(|t| says(field, cell, t, &page.habits)) {
                    left.swap_remove(i);
                    hits += 1;
                }
            }
            let title = column.path.join(" ");
            if best.as_ref().is_none_or(|b| hits > b.0)
                && text::tokens(&title).len() <= LONG
                && title.contains(char::is_alphabetic)
            {
                best = Some((hits, title));
            }
        }
    }
    let (hits, title) = best?;
    let enough = hits * 2 >= truths.len() && (hits >= 2 || truths.len() == 1);
    enough.then(|| (title, hits as f32 / truths.len() as f32))
}

/// Add to every field the captions that the corrected documents print for it.
/// `data` holds the records of each document that the field belongs to.
pub(super) fn teach(field: &mut Field, data: &[(usize, Vec<&Value>)], pages: &[Page]) {
    let list = |v: &Value| v.as_array().is_some_and(|a| a.iter().any(Value::is_object));
    match &mut field.kind {
        Kind::Object(fields) => {
            for f in fields {
                let own: Vec<(usize, Vec<&Value>)> = data
                    .iter()
                    .map(|(at, all)| (*at, all.iter().filter_map(|v| v.get(&f.name)).collect()))
                    .collect();
                teach(f, &own, pages);
            }
        }
        Kind::List(item) if matches!(item.kind, Kind::Object(_)) => {
            let own: Vec<(usize, Vec<&Value>)> = data
                .iter()
                .map(|(at, all)| {
                    let lists = all.iter().filter(|v| list(v)).filter_map(|v| v.as_array());
                    (*at, lists.flatten().collect())
                })
                .collect();
            teach(item, &own, pages);
        }
        Kind::List(_) | Kind::Boolean => {}
        _ => {
            let mut votes = Votes::default();
            for (at, truths) in data {
                let page = &pages[*at];
                let mut mine = heard(field, truths, page);
                if truths.len() > 1
                    && let Some((title, share)) = headed(field, truths, page)
                {
                    let key = text::tokens(&title);
                    let slot = mine.entry(key).or_insert((title, 0.));
                    slot.1 = slot.1.max(share);
                }
                votes.add(mine);
            }
            field.learned = votes.kept();
        }
    }
}

/// How much a caption looks like the name of a field: what each says of the other.
fn resembles(name: &str, caption: &str) -> f32 {
    let words = |s: &str| -> Vec<String> {
        let all = text::tokens(s).into_iter();
        all.filter(|t| !text::light(t) && t.len() > 1).collect()
    };
    let (a, b) = (words(name), words(caption));
    let share = |a: &[String], b: &[String]| -> f32 {
        let best = |x: &String| b.iter().map(|y| text::alike(x, y)).fold(0., f32::max);
        a.iter().map(best).sum::<f32>() / a.len().max(1) as f32
    };
    share(&a, &b) * share(&b, &a)
}

/// One amount may stand in several boxes, and every field that holds it learns the
/// captions of all of them. A caption belongs to the field that it resembles most.
pub(super) fn settle(shape: &mut Field) {
    let mut all = Vec::new();
    learned(shape, "", &mut all);
    let mut owners: BTreeMap<Vec<String>, (usize, f32)> = BTreeMap::new();
    for (path, l) in &all {
        let name = path.rsplit('.').next().unwrap_or(path);
        let own = owners.entry(text::tokens(&l.caption)).or_insert((0, 0.));
        own.0 += 1;
        own.1 = own.1.max(resembles(name, &l.caption));
    }
    fn prune(field: &mut Field, owners: &BTreeMap<Vec<String>, (usize, f32)>) {
        match &mut field.kind {
            Kind::Object(fields) => fields.iter_mut().for_each(|f| prune(f, owners)),
            Kind::List(item) => prune(item, owners),
            _ => {
                let name = field.name.clone();
                field.learned.retain(|l| {
                    let own = owners.get(&text::tokens(&l.caption));
                    own.is_none_or(|&(fields, best)| {
                        fields == 1 || best < 0.2 || resembles(&name, &l.caption) >= best - 0.01
                    })
                });
            }
        }
    }
    prune(shape, &owners);
}

/// For every field, the right values less the wrong ones.
#[derive(Default)]
pub(super) struct Balance(BTreeMap<String, i32>);

impl Balance {
    pub fn add(&mut self, given: &Value, truth: &Value) {
        let (mut ours, mut theirs) = (BTreeMap::new(), BTreeMap::new());
        gather(given, "", &mut ours);
        gather(truth, "", &mut theirs);
        for (path, values) in ours {
            let sum = self.0.entry(path.clone()).or_default();
            // The rows of a list may be shifted, so their order does not count.
            let left = theirs.entry(path).or_default();
            for value in values {
                *sum += match left.iter().position(|v| *v == value) {
                    Some(i) => {
                        left.swap_remove(i);
                        1
                    }
                    None => -1,
                };
            }
        }
    }
}

/// The values under every field, without the numbers of the records.
fn gather(data: &Value, path: &str, out: &mut BTreeMap<String, Vec<String>>) {
    let value = match data {
        Value::Object(map) => {
            for (key, value) in map {
                gather(value, &under(path, key), out);
            }
            return;
        }
        Value::Array(list) => return list.iter().for_each(|v| gather(v, path, out)),
        Value::Null => return,
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => format!("{:.4}", n.as_f64().unwrap_or_default()),
        Value::String(s) => plain(s),
    };
    if !value.is_empty() {
        out.entry(path.to_owned()).or_default().push(value);
    }
}

fn under(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

/// Take away the captions that did not make their field better.
pub(super) fn prove(field: &mut Field, path: &str, before: &Balance, after: &Balance) {
    match &mut field.kind {
        Kind::Object(fields) => {
            for f in fields {
                let path = under(path, &f.name);
                prove(f, &path, before, after);
            }
        }
        Kind::List(item) => prove(item, path, before, after),
        _ => {
            let of = |b: &Balance| b.0.get(path).copied().unwrap_or(0);
            if of(after) <= of(before) {
                field.learned.clear();
            }
        }
    }
}

/// The captions that were learned, by field, for a person to read.
pub fn learned<'a>(field: &'a Field, path: &str, out: &mut Vec<(String, &'a Learned)>) {
    match &field.kind {
        Kind::Object(fields) => {
            let mut seen = BTreeSet::new();
            for f in fields.iter().filter(|f| seen.insert(&f.name)) {
                learned(f, &under(path, &f.name), out);
            }
        }
        Kind::List(item) => learned(item, path, out),
        _ => out.extend(field.learned.iter().map(|l| (path.to_owned(), l))),
    }
}
