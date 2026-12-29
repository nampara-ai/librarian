//! Fill a schema from a parsed document by pointing. Every value is a run of
//! words that stand in the document; nothing is generated. A field without
//! sufficient evidence stays empty and says why.
mod aligned;
mod blanks;
mod check;
mod choose;
mod find;
mod flat;
mod habits;
mod learn;
mod letter;
mod loose;
pub mod near;
mod number;
mod plain;
mod post;
mod reckon;
mod rows;
mod shape;
mod sheet;
mod sums;
#[cfg(test)]
mod tests;
mod text;
mod trust;
mod twin;
mod value;

pub use choose::{CERTAIN, Chooser, Weights};
pub use find::{Candidate, FEATURES, Features, Lens, NAMES, Place};
pub use learn::{Example, Learned, learned};
pub use loose::describe;
pub use shape::{Field, Kind, read as read_shape};
pub use twin::Taught;

use crate::{
    layout::{self, Cell, DocumentInput, Element, Origin, PageInput, Rect, Role},
    records,
};
use choose::Choice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA: &str = "librarian-extract-v1";

#[derive(Deserialize)]
struct Input {
    source_blake3: String,
    document: layout::Document,
    #[serde(default)]
    pages: Vec<PageInput>,
    #[serde(default)]
    fonts: Vec<layout::Font>,
    /// Set when the file has no positions and the pages are ours.
    #[serde(skip)]
    places: Option<flat::Places>,
}

/// A field of a printed form as the form reader writes it into the layout.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Answer {
    page: u32,
    #[serde(default)]
    section: Option<String>,
    #[serde(default)]
    options: Vec<Tick>,
    #[serde(default)]
    caption_words: Vec<u32>,
    #[serde(default)]
    value_words: Vec<u32>,
}

/// One box of a question: the box as a word, then its label.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Tick {
    ticked: bool,
    #[serde(default)]
    words: Vec<u32>,
}

#[derive(Deserialize)]
struct Forms {
    document: Answers,
}

#[derive(Deserialize)]
struct Answers {
    #[serde(default)]
    fields: Vec<Answer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The value stands in the document at the given place.
    Found,
    /// The caption is printed and no value stands with it.
    Blank,
    /// Something was found but the evidence is too weak. The value is withheld.
    Unsure,
    /// No caption of this field was found.
    Absent,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Found {
    /// JSON pointer into `data`.
    pub path: String,
    pub status: Status,
    /// The printed words, before any normalization.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bbox: Option<Rect>,
    /// Indices into the words of the page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
    /// The element of the layout, for a file without page positions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    /// Its row and column when the element is a table, counted from zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<[u32; 2]>,
    /// The printed caption or header path that names the value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    pub confidence: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// What else the captions of this field point to, best first, with the
    /// confidence of each. For a reviewer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<(String, f32)>,
    /// Why a person should look at this value. Empty for the others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub review: Vec<String>,
    /// What the confidence rests on, when a run records it for fitting.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<f32>,
}

/// How many other values a field lists for a reviewer.
const OFFERS: usize = 24;

impl Found {
    fn empty(path: String, status: Status, confidence: f32) -> Self {
        Self {
            path,
            status,
            printed: None,
            page: None,
            bbox: None,
            words: vec![],
            element: None,
            cell: None,
            caption: None,
            place: None,
            confidence,
            origin: None,
            offers: vec![],
            review: vec![],
            signals: vec![],
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Report {
    pub schema: String,
    pub source_blake3: String,
    pub data: Value,
    pub fields: Vec<Found>,
    /// Tables of the document with something to check: what the table records
    /// say about them, whether or not their rows are in `data`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<Checked>,
    /// Pages whose text is missing or cannot be relied on, and that OCR did not
    /// read. Values printed there are not found, or found wrong.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs_ocr: Vec<u32>,
    /// Every value the captions point to, when asked for. For fitting a chooser.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<Claim>,
}

/// What the table records find in a table. The rows and columns are those of the
/// layout.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Checked {
    pub element: String,
    pub page: u32,
    pub review: BTreeSet<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<records::Check>,
}

fn needs_ocr(document: &layout::Document) -> Vec<u32> {
    let pages = document.pages.iter();
    pages
        .filter(|p| p.tier == layout::Tier::Ocr)
        .map(|p| p.number)
        .collect()
}

fn checked(document: &layout::Document) -> Vec<Checked> {
    let tables = document.elements.iter().filter(|e| e.role == Role::Table);
    tables
        .filter_map(records::of)
        .filter(|t| !t.review.is_empty())
        .map(|t| Checked {
            element: t.element,
            page: t.page,
            review: t.review,
            checks: t.checks,
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Claim {
    pub path: String,
    pub printed: String,
    pub value: Option<Value>,
    pub features: Features,
    pub score: f32,
}

struct Reader<'a> {
    sheets: Vec<sheet::Sheet>,
    pages: &'a [PageInput],
    vocabulary: sheet::Vocabulary,
    habits: habits::Habits,
    grids: Vec<rows::Grid>,
    chooser: &'a dyn Chooser,
    titles: Vec<&'a Element>,
    /// Confidence below which a value is withheld.
    certain: f32,
    record: bool,
    claims: Vec<Claim>,
    /// Tables that belong to another list of the same object.
    denied: BTreeSet<usize>,
    found: Vec<Found>,
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Leaves of an object with their pointer and the names around them. Lists are
/// returned apart.
type Leaves<'a> = Vec<(&'a Field, Vec<&'a str>, String)>;

fn flatten<'a>(
    fields: &'a [Field],
    path: &str,
    around: &[&'a str],
    leaves: &mut Leaves<'a>,
    lists: &mut Leaves<'a>,
) {
    for field in fields {
        let here = format!("{path}/{}", escape(&field.name));
        match &field.kind {
            Kind::Object(inner) => {
                let mut around = around.to_vec();
                around.push(&field.name);
                flatten(inner, &here, &around, leaves, lists);
            }
            Kind::List(_) => lists.push((field, around.to_vec(), here)),
            _ => leaves.push((field, around.to_vec(), here)),
        }
    }
}

fn skeleton(field: &Field) -> Value {
    match &field.kind {
        Kind::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|f| (f.name.clone(), skeleton(f)))
                .collect::<Map<_, _>>(),
        ),
        Kind::List(_) => Value::Array(vec![]),
        _ => Value::Null,
    }
}

/// Measure how full the record of every value is against the fullest one of its
/// list: a record made of parts of others is half empty.
fn fullness(found: &mut [Found]) {
    // The path of a record ends in its number.
    fn record(path: &str) -> Option<&str> {
        let mut end = path.rfind('/')?;
        while let Some(start) = path[..end].rfind('/') {
            if path[start + 1..end].bytes().all(|b| b.is_ascii_digit()) {
                return Some(&path[..end]);
            }
            end = start;
        }
        None
    }
    let list = |record: &str| record.rfind('/').map_or(0, |i| i);
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let mut most: BTreeMap<String, usize> = BTreeMap::new();
    for f in found.iter().filter(|f| f.status == Status::Found) {
        if let Some(r) = record(&f.path) {
            *count.entry(r.to_owned()).or_default() += 1;
        }
    }
    for (r, &n) in &count {
        let best = most.entry(r[..list(r)].to_owned()).or_default();
        *best = (*best).max(n);
    }
    for f in found.iter_mut().filter(|f| !f.signals.is_empty()) {
        let share = record(&f.path)
            .and_then(|r| Some(*count.get(r)? as f32 / *most.get(&r[..list(r)])? as f32));
        f.signals.push(share.unwrap_or(1.));
    }
}

/// Give every value the confidence that such values deserved on the pages the
/// estimate was fitted on, and withhold those below the limit.
fn believe(found: &mut [Found], data: &mut Value, certain: f32, unread: &[u32]) {
    for f in found.iter_mut().filter(|f| f.status == Status::Found) {
        let measured = trust::belief(&f.signals);
        let unread = f.page.is_some_and(|p| unread.contains(&p));
        if measured.is_none() && !unread {
            continue;
        }
        let mut sure = measured.unwrap_or(f.confidence);
        // The cells of a table support each other. They were as often right there.
        if f.place != Some(Place::Cell) {
            sure = trust::lowered(sure, unread, f.place == Some(Place::Inline));
        }
        f.confidence = sure;
        // An entry of a plain list has no name to stay behind.
        let entry = f
            .path
            .rsplit('/')
            .next()
            .is_some_and(|k| k.bytes().all(|b| b.is_ascii_digit()));
        // A table was already judged as a whole before its cells were taken.
        let enough = match f.place {
            Some(Place::Cell) => certain / 2.,
            _ => certain,
        };
        if sure < enough
            && !entry
            && let Some(slot) = data.pointer_mut(&f.path)
        {
            *slot = Value::Null;
            f.status = Status::Unsure;
        }
    }
}

/// Below this confidence a value was wrong too often on the pages it was measured
/// on to be used unseen. The columns of a table support each other, so its cells
/// are right more often at the same confidence.
pub fn review_below(place: Option<Place>) -> f32 {
    if place == Some(Place::Cell) { 0.7 } else { 0.8 }
}

/// The values on pages of a list where a field is empty in every row, although it
/// was filled in at least half of the rows of an earlier page. A column that was
/// read as its neighbour leaves such a gap, whatever led to it.
fn gaps(found: &[Found]) -> BTreeSet<usize> {
    /// Values of some rows, each with its index and the name of its field.
    type Cells<'a> = Vec<(usize, &'a str)>;
    let mut lists: BTreeMap<&str, BTreeMap<usize, Cells<'_>>> = BTreeMap::new();
    for (i, f) in found.iter().enumerate() {
        if f.status != Status::Found || f.place != Some(Place::Cell) {
            continue;
        }
        let mut from = 0;
        for part in f.path.split('/') {
            let to = from + part.len();
            if to < f.path.len()
                && let Ok(row) = part.parse()
            {
                let rows = lists.entry(&f.path[..from]).or_default();
                rows.entry(row).or_default().push((i, &f.path[to + 1..]));
                break;
            }
            from = to + 1;
        }
    }
    let mut out = BTreeSet::new();
    for rows in lists.values() {
        // The rows of every page, with their number.
        let mut parts: Vec<(Option<u32>, usize, Cells<'_>)> = Vec::new();
        for cells in rows.values() {
            let page = found[cells[0].0].page;
            if !parts.iter().any(|p| p.0 == page) {
                parts.push((page, 0, Vec::new()));
            }
            for part in parts.iter_mut().filter(|p| p.0 == page) {
                part.1 += 1;
                part.2.extend(cells);
            }
        }
        let mut before: BTreeSet<&str> = BTreeSet::new();
        for (_, rows, cells) in &parts {
            let mut filled: BTreeMap<&str, usize> = BTreeMap::new();
            for c in cells {
                *filled.entry(c.1).or_default() += 1;
            }
            if *rows >= 2 && before.iter().any(|name| !filled.contains_key(name)) {
                out.extend(cells.iter().map(|c| c.0));
            }
            before.extend(filled.iter().filter(|f| *f.1 * 2 >= *rows).map(|f| *f.0));
        }
    }
    out
}

/// Say which of the given values a person should look at. A printed total that its
/// rows do not add up to, or a column that ends at a page, lowers the confidence of
/// these rows and changes nothing else.
fn review(found: &mut [Found], unread: &[u32]) {
    for i in gaps(found) {
        found[i].review.push("column_missing".into());
        found[i].confidence *= 0.7;
    }
    for f in found.iter_mut().filter(|f| f.status == Status::Found) {
        if f.page.is_some_and(|p| unread.contains(&p)) {
            f.review.push("unreliable_text".into());
        }
        if f.review.iter().any(|r| r == "total_disagrees") {
            f.confidence *= 0.7;
        }
        let print = f.printed.as_deref().unwrap_or("");
        let name = f.path.rsplit('/').next().unwrap_or("");
        if check::verdict(name, print) == Some(false) {
            f.review.push("check_digit".into());
            f.confidence *= 0.6;
        }
        if f.confidence < review_below(f.place) {
            f.review.push("low_confidence".into());
        }
    }
}

/// An empty list that may be null says so, like every other field without a value.
fn emptied(field: &Field, data: &mut Value) {
    match (&field.kind, data) {
        (Kind::Object(fields), Value::Object(map)) => {
            for f in fields {
                if let Some(value) = map.get_mut(&f.name) {
                    emptied(f, value);
                }
            }
        }
        (Kind::List(_), data) if field.nullable && data.as_array().is_some_and(Vec::is_empty) => {
            *data = Value::Null;
        }
        (Kind::List(item), Value::Array(all)) => {
            for value in all {
                emptied(item, value);
            }
        }
        _ => {}
    }
}

fn input(layout: &[u8]) -> Result<Input, String> {
    let mut input: Input = serde_json::from_slice(layout)
        .map_err(|e| format!("Expected a parse layout with words: {e}"))?;
    if input.document.schema != layout::SCHEMA {
        return Err("Unsupported parse layout".into());
    }
    if input.pages.is_empty() && input.document.stats.elements > 0 {
        let placed = |e: &Element| e.bbox.w > 0. || e.bbox.h > 0.;
        if input.document.elements.iter().any(placed) {
            return Err("The parse layout has no word positions. Parse again with --words".into());
        }
        let (pages, places) = flat::set(&mut input.document);
        input.pages = pages;
        input.fonts = [false, true]
            .map(|bold| layout::Font {
                bold,
                ..layout::Font::default()
            })
            .into();
        input.places = Some(places);
    }
    Ok(input)
}

/// Fill `shape` from the exact bytes of a parse layout written with word
/// positions.
pub fn extract(
    layout: &[u8],
    shape: &Field,
    chooser: &dyn Chooser,
    certain: f32,
    record: bool,
    taught: &[Taught],
) -> Result<Report, String> {
    let input = input(layout)?;
    let forms: Forms = serde_json::from_slice(layout).map_err(|e| e.to_string())?;
    let mut report = fill(
        &DocumentInput {
            format: input.document.format.clone(),
            fonts: input.fonts,
            pages: input.pages,
            outline: vec![],
        },
        &input.document,
        &forms.document.fields,
        &input.source_blake3,
        &Task {
            shape,
            chooser,
            certain,
            record,
            taught,
        },
    )?;
    if let Some(places) = &input.places {
        flat::name(&mut report, places);
    }
    Ok(report)
}

/// The words, the lines and the tables of a document.
fn look(
    input: &DocumentInput,
    document: &layout::Document,
    answers: &[Answer],
) -> (sheet::Vocabulary, learn::Page) {
    let mut vocabulary = sheet::Vocabulary::default();
    let bold = |font: u32| input.fonts.get(font as usize).is_some_and(|f| f.bold);
    let numbers = layout::thousands::numbers_of(&input.pages);
    let mut sheets: Vec<_> = input
        .pages
        .iter()
        .zip(&numbers)
        .map(|(p, n)| sheet::read(p, n, document, bold, &mut vocabulary))
        .collect();
    for sheet in &mut sheets {
        sheet.attach(answers, &mut vocabulary);
    }
    let sizes: Vec<(f32, f32)> = input.pages.iter().map(|p| (p.width, p.height)).collect();
    let habits = habits::of(&sheets, &sizes);
    let mut grids = Vec::new();
    let mut near: Vec<String> = Vec::new();
    for e in &document.elements {
        match e.role {
            Role::Heading | Role::Title => near = vec![e.text.clone()],
            Role::Caption => near.push(e.text.clone()),
            Role::Table => {
                let parts = rows::apart(e);
                let whole = std::slice::from_ref(e);
                for e in if parts.is_empty() { whole } else { &parts[..] } {
                    if let Some(table) = records::of(e) {
                        grids.push(rows::grid(table, e.bbox, &near, &mut vocabulary));
                    }
                }
            }
            _ => {}
        }
        near.truncate(3);
    }
    for (sheet, page) in sheets.iter().zip(&input.pages) {
        let origin = page.words.first().map(|w| w.origin).unwrap_or_default();
        for e in aligned::tables(sheet, origin) {
            if let Some(table) = records::of(&e) {
                let mut grid = rows::grid(table, e.bbox, &[], &mut vocabulary);
                grid.aligned = true;
                grids.push(grid);
            }
        }
    }
    let page = learn::Page {
        sheets,
        grids,
        habits,
    };
    (vocabulary, page)
}

/// Give a schema the captions that corrected documents print for its fields, and
/// return where each of them holds its values.
pub fn teach(
    shape: &mut Field,
    examples: &[Example],
    chooser: &dyn Chooser,
) -> Result<Vec<Taught>, String> {
    let read = |e: &Example, shape: &Field| -> Result<(Report, learn::Page), String> {
        let input = input(&e.layout)?;
        let forms: Forms = serde_json::from_slice(&e.layout).map_err(|e| e.to_string())?;
        let own = DocumentInput {
            format: input.document.format.clone(),
            fonts: input.fonts,
            pages: input.pages,
            outline: vec![],
        };
        let answers = &forms.document.fields;
        let task = Task {
            shape,
            chooser,
            certain: CERTAIN,
            record: false,
            taught: &[],
        };
        let report = fill(&own, &input.document, answers, "", &task)?;
        Ok((report, look(&own, &input.document, answers).1))
    };
    let mut pages = Vec::new();
    let mut slots = Vec::new();
    let mut before = learn::Balance::default();
    for e in examples {
        // A value that is given right without any help says where it stands.
        let (report, page) = read(e, shape)?;
        before.add(&report.data, &e.data);
        slots.push(learn::slots(shape, &e.data, &page, &report));
        pages.push(page);
    }
    let data: Vec<(usize, Vec<&Value>)> = examples
        .iter()
        .enumerate()
        .map(|(i, e)| (i, vec![&e.data]))
        .collect();
    learn::teach(shape, &data, &pages);
    learn::settle(shape);
    // What was learned has to prove itself on the documents it was learned from.
    let mut after = learn::Balance::default();
    for e in examples {
        after.add(&read(e, shape)?.0.data, &e.data);
    }
    learn::prove(shape, "", &before, &after);
    let taught = pages.into_iter().zip(slots);
    Ok(taught.map(|(page, slots)| Taught { page, slots }).collect())
}

/// What is asked of a document, and how.
pub struct Task<'a> {
    pub shape: &'a Field,
    pub chooser: &'a dyn Chooser,
    /// Confidence below which a value is withheld.
    pub certain: f32,
    /// Keep every candidate and what each confidence rests on, for fitting.
    pub record: bool,
    /// Corrected documents, for the places where copies of a form hold values.
    pub taught: &'a [Taught],
}

pub fn fill(
    input: &DocumentInput,
    document: &layout::Document,
    answers: &[Answer],
    source: &str,
    task: &Task<'_>,
) -> Result<Report, String> {
    let Task {
        shape,
        chooser,
        certain,
        record,
        taught,
    } = *task;
    let (vocabulary, seen) = look(input, document, answers);
    let mut reader = Reader {
        sheets: seen.sheets,
        pages: &input.pages,
        vocabulary,
        habits: seen.habits,
        grids: seen.grids,
        titles: document
            .elements
            .iter()
            .filter(|e| matches!(e.role, Role::Title | Role::Heading | Role::Caption))
            .collect(),
        chooser,
        certain,
        record,
        claims: vec![],
        denied: BTreeSet::new(),
        found: vec![],
    };
    let mut data = skeleton(shape);
    match &shape.kind {
        Kind::Object(fields) => {
            reader.object(fields, "", &mut data, Region::ALL);
        }
        Kind::List(_) => {
            data = Value::Array(vec![]);
            reader.list(shape, "", &mut data, Region::ALL, false);
        }
        _ => return Err("The schema must describe a record or a list of records".into()),
    }
    fullness(&mut reader.found);
    let needs_ocr = needs_ocr(document);
    believe(&mut reader.found, &mut data, certain, &needs_ocr);
    if let Kind::Object(fields) = &shape.kind {
        reader.recall(fields, taught, &mut data);
    }
    review(&mut reader.found, &needs_ocr);
    emptied(shape, &mut data);
    if !record {
        reader.found.iter_mut().for_each(|f| f.signals.clear());
    }
    Ok(Report {
        schema: SCHEMA.into(),
        source_blake3: source.into(),
        data,
        fields: reader.found,
        tables: checked(document),
        needs_ocr,
        claims: reader.claims,
    })
}

/// The field that a cell is given to: its place in the record, and the path of
/// that record in the data.
#[derive(Clone, Copy)]
struct Goal<'a> {
    field: &'a Field,
    at: &'a str,
    path: &'a str,
}

/// A cell of a table, with the header that names it and how well it does so.
#[derive(Clone)]
struct Entry<'a> {
    cell: &'a Cell,
    table: &'a records::Table,
    caption: String,
    strength: f32,
}

/// The records of one list: their fields, the lists inside them, and what the
/// captions of the region point to.
struct Item<'a> {
    item: &'a Field,
    leaves: &'a Leaves<'a>,
    inner: &'a Leaves<'a>,
    candidates: &'a [Candidate],
    path: &'a str,
}

/// What corrected copies of a form point to: one print, and how many say so.
struct Pointed<'a> {
    votes: usize,
    seen: &'a twin::Seen,
    words: Vec<usize>,
    printed: String,
    meaning: Option<Value>,
}

impl Reader<'_> {
    fn object(&mut self, fields: &[Field], path: &str, data: &mut Value, region: Region) {
        let (mut leaves, mut lists) = (vec![], vec![]);
        flatten(fields, "", &[], &mut leaves, &mut lists);
        let candidates = self.gather(&leaves);
        self.settle(&leaves, &candidates, path, data, region);
        self.filled(&leaves, path, data, region);
        self.titled(&leaves, path, data, region, false);
        self.posted(&leaves, path, data, region);
        if region.whole() {
            self.uncaptioned(&leaves, path, data);
        }
        // A table belongs to the one list that it fits best.
        let mut owner: BTreeMap<usize, (f32, usize)> = BTreeMap::new();
        if lists.len() > 1 {
            for (i, (field, _, _)) in lists.iter().enumerate() {
                for (grid, score) in self.fitting(field, region) {
                    if owner.get(&grid).is_none_or(|o| score > o.0) {
                        owner.insert(grid, (score, i));
                    }
                }
            }
        }
        let before = self.denied.clone();
        for (i, (field, _, at)) in lists.iter().enumerate() {
            // Two lists that both fit it well are two views of one table.
            let own = self.fitting(field, region);
            let shares = |grid: usize, best: f32| {
                own.iter()
                    .any(|&(g, s)| g == grid && s >= 3. && s >= 0.75 * best)
            };
            let others = owner.iter().filter(|(g, o)| o.1 != i && !shares(**g, o.0));
            self.denied.extend(others.map(|o| *o.0));
            if let Some(slot) = data.pointer_mut(at) {
                self.list(
                    field,
                    &format!("{path}{at}"),
                    slot,
                    region,
                    with_labels(&lists),
                );
            }
            self.denied = before.clone();
        }
    }

    /// The tables a list can be read from, and how well each fits.
    fn fitting(&self, list: &Field, region: Region) -> Vec<(usize, f32)> {
        let Kind::List(item) = &list.kind else {
            return vec![];
        };
        let Kind::Object(fields) = &item.kind else {
            return vec![];
        };
        let (mut leaves, mut inner) = (vec![], vec![]);
        flatten(fields, "", &[], &mut leaves, &mut inner);
        let deeper: Vec<(usize, f32)> = inner
            .iter()
            .flat_map(|(f, _, _)| self.fitting(f, region))
            .collect();
        if !deeper.is_empty() {
            return deeper;
        }
        self.tables(&leaves, !inner.is_empty(), region)
            .iter()
            .map(|m| (m.grid, m.score))
            .collect()
    }

    fn gather(&self, leaves: &Leaves<'_>) -> Vec<Candidate> {
        let lens = lens(leaves, &self.vocabulary);
        find::candidates(&lens, &self.sheets, &self.vocabulary, &self.habits)
    }

    fn at(&self, page: u32) -> usize {
        self.sheets
            .iter()
            .position(|s| s.number == page)
            .unwrap_or(0)
    }

    /// Fill single values from the candidates of a region. Returns how many were
    /// found.
    fn settle(
        &mut self,
        leaves: &Leaves<'_>,
        candidates: &[Candidate],
        path: &str,
        data: &mut Value,
        region: Region,
    ) -> usize {
        let lens = lens(leaves, &self.vocabulary);
        let inside = |c: &Candidate, w: usize| {
            region.holds(c.site.sheet, &self.sheets[c.site.sheet].words[w].bbox)
        };
        let candidates: Vec<Candidate> = candidates
            .iter()
            .filter(|c| {
                region.whole()
                    || inside(c, c.site.words[0]) && c.value.iter().all(|&w| inside(c, w))
            })
            .cloned()
            .collect();
        let mut scores: Vec<f32> = candidates
            .iter()
            .map(|c| {
                // Over a column of numbers a caption names them all and not one.
                let many = c.place == Place::Below
                    && lens.wanted[c.field].sort.counts()
                    && self.sheets[c.site.sheet].column(&c.value);
                self.chooser.score(&lens, c) * if many { 0.6 } else { 1. }
            })
            .collect();
        sums::settle(&lens, &candidates, &mut scores, &self.sheets, &self.habits);
        let mut count = 0;
        for (f, ((field, _, at), choice)) in leaves
            .iter()
            .zip(choose::choose(&lens, &candidates, &scores, self.certain))
            .enumerate()
        {
            let (mut status, index, confidence) = match choice {
                Choice::Taken(i, p) => (Status::Found, Some(i), p),
                Choice::Blank(i, p) => (Status::Blank, Some(i), p),
                Choice::Unsure(i, p) => (Status::Unsure, Some(i), p),
                Choice::Absent => (Status::Absent, None, 0.),
            };
            let mut found = Found::empty(format!("{path}{at}"), status, confidence);
            let say = |sheet: usize, words: &[usize]| {
                words
                    .iter()
                    .map(|&w| self.sheets[sheet].words[w].text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let mut offers: Vec<(String, f32)> = Vec::new();
            let mut mine: Vec<usize> = (0..candidates.len())
                .filter(|&i| candidates[i].field == f && !candidates[i].value.is_empty())
                .collect();
            mine.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
            for i in mine {
                let c = &candidates[i];
                let printed = trimmed(&say(c.site.sheet, &c.value)).to_owned();
                if offers.len() < OFFERS
                    && !printed.is_empty()
                    && !offers.iter().any(|o| o.0 == printed)
                {
                    offers.push((printed, scores[i]));
                }
            }
            if let Some(c) = index.map(|i| &candidates[i]) {
                let sheet = &self.sheets[c.site.sheet];
                found.page = Some(sheet.number);
                found.caption = Some(say(c.site.sheet, &c.site.words));
                found.place = Some(c.place);
                if status != Status::Blank && !c.value.is_empty() {
                    let printed = trimmed(&say(c.site.sheet, &c.value)).to_owned();
                    let meaning = value::meaning(field, &printed, &self.habits);
                    let meaning = meaning.map(|v| match address(field, sheet, &c.value) {
                        Some(lines) => Value::String(lines),
                        None => v,
                    });
                    if status == Status::Found {
                        match meaning {
                            Some(v) => {
                                if let Some(slot) = data.pointer_mut(at) {
                                    *slot = v;
                                    count += 1;
                                }
                            }
                            None => status = Status::Unsure,
                        }
                    }
                    offers.retain(|o| o.0 != printed);
                    found.status = status;
                    found.printed = Some(printed);
                    found.words = c.value.iter().map(|&w| sheet.words[w].index).collect();
                    found.bbox = find::area(sheet, &c.value);
                    found.origin = found
                        .words
                        .first()
                        .map(|&w| self.pages[c.site.sheet].words[w as usize].origin);
                }
            }
            if let Some((i, c)) = index.map(|i| (i, &candidates[i]))
                && found.status == Status::Found
            {
                found.signals = self.trust(c, scores[i], &offers, &found, region);
            }
            found.offers = offers;
            if self.record {
                for (i, c) in candidates
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.field == f && !c.value.is_empty())
                {
                    let printed = trimmed(&say(c.site.sheet, &c.value)).to_owned();
                    self.claims.push(Claim {
                        path: found.path.clone(),
                        value: value::meaning(field, &printed, &self.habits),
                        printed,
                        features: c.features,
                        score: scores[i],
                    });
                }
            }
            self.found.push(found);
        }
        count
    }

    /// How unsure the reading of some words is: that of the worst of them.
    fn doubt(&self, page: usize, words: &[u32]) -> f32 {
        let all = &self.pages[page].words;
        let sure = words
            .iter()
            .filter_map(|&w| all.get(w as usize))
            .map(|w| w.confidence);
        1. - sure.fold(1., f32::min)
    }

    /// What speaks for and against a single value.
    fn trust(
        &self,
        c: &Candidate,
        score: f32,
        offers: &[(String, f32)],
        found: &Found,
        region: Region,
    ) -> Vec<f32> {
        let odds = |p: f32| (p.clamp(1e-3, 0.999) / (1. - p.clamp(1e-3, 0.999))).ln();
        let plain = |s: &str| {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        };
        let own = plain(found.printed.as_deref().unwrap_or(""));
        let rivals: Vec<f32> = offers
            .iter()
            // The number of the item tells the fields of one name apart.
            .filter(|o| plain(&o.0) != own && !c.site.sealed)
            .map(|o| o.1)
            .collect();
        let best = rivals.iter().copied().fold(1e-3, f32::max);
        let close = rivals.iter().filter(|&&r| r > score * 0.5).count();
        let flag = |b: bool| f32::from(u8::from(b));
        let words = &self.pages[c.site.sheet].words;
        vec![
            1.,
            odds(score),
            (odds(score) - odds(best)).clamp(0., 8.),
            (1. + close as f32).ln(),
            flag(
                found
                    .words
                    .iter()
                    .any(|&w| words[w as usize].origin != Origin::Native),
            ),
            c.site.likeness,
            flag(c.site.colon),
            c.features[13],
            flag(own.chars().any(|c| c.is_ascii_digit())),
            flag(!region.whole()),
            flag(c.place == Place::Right),
            flag(c.place == Place::Below),
            flag(found.words.len() > 6),
            self.doubt(c.site.sheet, &found.words),
            c.features[14],
        ]
    }

    /// Values from the places where corrected copies of the form hold theirs. They
    /// fill a field that has none and confirm or question one that has. Nothing is
    /// replaced: where caption and place disagree, neither is given.
    fn recall(&mut self, fields: &[Field], taught: &[Taught], data: &mut Value) {
        let mut by: BTreeMap<String, Vec<twin::Seen>> = BTreeMap::new();
        for seen in taught.iter().flat_map(|t| twin::seen(t, &self.sheets)) {
            by.entry(seen.path.clone()).or_default().push(seen);
        }
        let (mut leaves, mut lists) = (vec![], vec![]);
        flatten(fields, "", &[], &mut leaves, &mut lists);
        for (field, _, at) in &leaves {
            let Some(all) = by.get(at) else { continue };
            // What each copy points to: the words, their print and their meaning.
            let sort = value::expected(field);
            let mut said: Vec<Pointed<'_>> = Vec::new();
            for seen in all {
                let sheet = &self.sheets[seen.sheet];
                let print: Vec<&str> = seen
                    .words
                    .iter()
                    .map(|&w| sheet.words[w].text.as_str())
                    .collect();
                let part = match sort {
                    value::Sort::Text => Some(0..print.len()),
                    _ => {
                        let tied = find::tied(sheet, &seen.words);
                        value::find(sort, &print, &tied, &self.habits).map(|f| f.0)
                    }
                };
                let part = part.unwrap_or(0..0);
                let printed = trimmed(&print[part.clone()].join(" ")).to_owned();
                let meaning = value::meaning(field, &printed, &self.habits);
                let words = seen.words[part].to_vec();
                match said.iter_mut().find(|s| s.printed == printed) {
                    Some(s) => s.votes += 1,
                    None => said.push(Pointed {
                        votes: 1,
                        seen,
                        words,
                        printed,
                        meaning,
                    }),
                }
            }
            let best = said.into_iter().max_by(|a, b| {
                (a.votes, a.seen.sure)
                    .partial_cmp(&(b.votes, b.seen.sure))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let Some(Pointed {
                votes,
                seen,
                words,
                printed,
                meaning,
            }) = best
            else {
                continue;
            };
            // Print that does not read as the field asks proves nothing, and so
            // does an empty place.
            let Some(meaning) = meaning.filter(|_| !words.is_empty()) else {
                continue;
            };
            let sheet = &self.sheets[seen.sheet];
            let own: Vec<u32> = words.iter().map(|&w| sheet.words[w].index).collect();
            let doubt = self.doubt(seen.sheet, &own);
            // Of several copies most have to point to the same print.
            let alone = all.len() > 1 && votes * 2 <= all.len();
            let sure = match doubt {
                d if alone || d >= 0.3 => 0.35,
                d if d >= 0.1 => 0.65,
                _ => 0.8,
            };
            let at_place = Found {
                printed: Some(printed.clone()),
                page: Some(sheet.number),
                bbox: find::area(sheet, &words),
                origin: own
                    .first()
                    .map(|&w| self.pages[seen.sheet].words[w as usize].origin),
                words: own,
                place: Some(Place::Learned),
                ..Found::empty(at.clone(), Status::Found, sure)
            };
            let known = self.found.iter_mut().find(|f| f.path == *at);
            match known.filter(|f| f.status == Status::Found) {
                // Caption and place agree.
                Some(f) if f.printed.as_ref() == Some(&printed) => {
                    f.confidence = f.confidence.max(0.93);
                }
                // They do not, and either is as often wrong as right.
                Some(f) if !alone => {
                    let caption = (f.printed.take().unwrap_or_default(), 0.4);
                    f.offers.retain(|o| o.0 != caption.0 && o.0 != printed);
                    f.offers.insert(0, (printed, 0.4));
                    f.offers.insert(0, caption);
                    f.confidence = 0.4;
                    f.review.push("place_disagrees".into());
                    if self.certain > 0.4 {
                        f.status = Status::Unsure;
                        if let Some(slot) = data.pointer_mut(at) {
                            *slot = Value::Null;
                        }
                    }
                    f.printed = f.offers.first().map(|o| o.0.clone());
                }
                Some(_) => {}
                None if sure >= self.certain => {
                    self.found.retain(|f| f.path != *at);
                    self.found.push(at_place);
                    if let Some(slot) = data.pointer_mut(at) {
                        *slot = meaning;
                    }
                }
                None => {
                    // Too weak to give, and worth showing to a reviewer.
                    match self.found.iter_mut().find(|f| f.path == *at) {
                        Some(f) if !f.offers.iter().any(|o| o.0 == printed) => {
                            f.offers.insert(0, (printed, sure));
                        }
                        Some(_) => {}
                        None => self.found.push(Found {
                            status: Status::Unsure,
                            ..at_place
                        }),
                    }
                }
            }
        }
    }

    /// Values from the blanks of the sentences that a description quotes.
    fn filled(&mut self, leaves: &Leaves<'_>, path: &str, data: &mut Value, region: Region) {
        for (field, _, at) in leaves.iter().filter(|l| !l.0.sentences.is_empty()) {
            let name: Vec<String> = text::tokens(&field.name);
            let mut best: Option<(usize, usize, Vec<usize>, String)> = None;
            for sentence in &field.sentences {
                let Some(parts) = blanks::parts(sentence) else {
                    continue;
                };
                let Some(own) = blanks::blank(field, &parts) else {
                    continue;
                };
                for (n, sheet) in self.sheets.iter().enumerate() {
                    for copy in blanks::copies(sheet, &parts) {
                        let inside = region.holds(n, &sheet.words[copy.start].bbox);
                        let Some(words) = copy.blanks.get(own).filter(|_| inside) else {
                            continue;
                        };
                        // Of two sentences alike, the one under the name of the field.
                        let y = sheet.words[copy.start].bbox.y;
                        let size = sheet.words[copy.start].size.max(4.);
                        let near = sheet
                            .words
                            .iter()
                            .filter(|w| w.bbox.y <= y + size && w.bbox.y > y - 3. * size)
                            .flat_map(|w| &w.tokens);
                        let near: BTreeSet<&str> = near
                            .map(|&t| self.vocabulary.names[t as usize].as_str())
                            .collect();
                        let known = name.iter().filter(|t| {
                            near.iter()
                                .any(|n| n == t || t.len() >= 4 && n.starts_with(t.as_str()))
                        });
                        let known = known.count() * 4 + parts.len();
                        if best.as_ref().is_none_or(|b| known > b.0) {
                            best = Some((known, n, words.clone(), sentence.clone()));
                        }
                    }
                }
            }
            let Some((_, n, words, sentence)) = best else {
                continue;
            };
            let sheet = &self.sheets[n];
            let printed: Vec<&str> = words
                .iter()
                .map(|&w| sheet.words[w].text.as_str())
                .collect();
            let printed = trimmed(&printed.join(" ")).to_owned();
            let meaning = value::meaning(field, &printed, &self.habits);
            let pointer = format!("{path}{at}");
            self.found.retain(|f| f.path != pointer);
            if let Some(slot) = data.pointer_mut(at) {
                *slot = meaning.clone().unwrap_or(Value::Null);
            }
            let status = match (&meaning, printed.is_empty()) {
                (Some(_), _) => Status::Found,
                (None, true) => Status::Blank,
                _ => Status::Unsure,
            };
            let own: Vec<u32> = words.iter().map(|&w| sheet.words[w].index).collect();
            self.found.push(Found {
                printed: Some(printed).filter(|p| !p.is_empty()),
                page: Some(sheet.number),
                bbox: find::area(sheet, &words),
                origin: own.first().map(|&w| self.pages[n].words[w as usize].origin),
                words: own,
                caption: Some(sentence),
                place: Some(Place::Inline),
                ..Found::empty(pointer, status, 0.8)
            });
        }
    }

    /// A field that asks for a title takes the title of the document, or the
    /// nearest heading or caption of its region.
    fn titled(
        &mut self,
        leaves: &Leaves<'_>,
        path: &str,
        data: &mut Value,
        region: Region,
        nearest: bool,
    ) {
        // Of a region with a table, what stands above the table.
        let top = self
            .grids
            .iter()
            .filter(|g| !g.aligned && nearest && region.holds(self.at(g.table.page), &g.bbox))
            .map(|g| (self.at(g.table.page), g.bbox.y + 2.))
            .next_back();
        for (field, _, at) in leaves {
            let tokens = text::tokens(&field.name);
            let asks = tokens
                .iter()
                .any(|t| matches!(t.as_str(), "title" | "heading"));
            let numbered = tokens.len() <= 2 && tokens.iter().any(|t| t == "number");
            if !(asks || numbered && nearest) || !matches!(field.kind, Kind::Text) {
                continue;
            }
            let inside = |e: &&&Element| {
                region.holds(self.at(e.page), &e.bbox)
                    && top.is_none_or(|t| (self.at(e.page), e.bbox.y) < t)
            };
            let title = if nearest {
                self.titles.iter().rfind(inside)
            } else {
                self.titles
                    .iter()
                    .filter(inside)
                    .find(|e| e.role == Role::Title)
            };
            let Some(title) = title else { continue };
            // Table 34. Persons by age: a number and a title.
            let (number, rest) = numbered_title(&title.text);
            let printed = match (asks, number) {
                (true, _) => rest,
                // The caption must name the same thing as the key: table number.
                (false, Some((noun, number))) if tokens.contains(&noun) => number,
                _ => continue,
            };
            if asks && !data.pointer(at).is_some_and(Value::is_null) {
                continue;
            }
            let pointer = format!("{path}{at}");
            if let Some(slot) = data.pointer_mut(at) {
                *slot = Value::String(printed.to_owned());
            }
            self.found.retain(|f| f.path != pointer);
            self.found.push(Found {
                printed: Some(printed.to_owned()),
                page: Some(title.page),
                bbox: Some(title.bbox),
                words: title.words.clone(),
                place: Some(Place::Heading),
                origin: Some(title.origin),
                ..Found::empty(pointer, Status::Found, 0.6)
            });
        }
    }

    /// Fields that ask for a part of an address take it from the addresses of the
    /// region: from the one whose surroundings name the same party, or from the
    /// only one there is.
    fn posted(&mut self, leaves: &Leaves<'_>, path: &str, data: &mut Value, region: Region) {
        let mut groups: BTreeMap<Vec<String>, Vec<(usize, post::Part)>> = BTreeMap::new();
        for (i, (field, around, _)) in leaves.iter().enumerate() {
            if let Some((part, whose)) = post::asks(&field.name, around) {
                groups.entry(whose).or_default().push((i, part));
            }
        }
        if groups.is_empty() {
            return;
        }
        let mut all: Vec<(usize, post::Post)> = Vec::new();
        for (s, sheet) in self.sheets.iter().enumerate() {
            let own = post::posts(sheet).into_iter();
            all.extend(own.filter(|p| region.holds(s, &p.bbox)).map(|p| (s, p)));
        }
        for (whose, fields) in groups {
            // A name found right above an address says whose it is.
            let owner = |s: usize, p: &post::Post| {
                self.found.iter().any(|f| {
                    let own = f.path.strip_prefix(path).unwrap_or("").to_lowercase();
                    f.status == Status::Found
                        && f.page == Some(self.sheets[s].number)
                        && own.contains("name")
                        && !whose.is_empty()
                        && whose.iter().all(|w| own.contains(w.as_str()))
                        && p.name
                            .iter()
                            .any(|&w| f.words.contains(&self.sheets[s].words[w].index))
                })
            };
            let mut near: Vec<(f32, usize)> = all
                .iter()
                .enumerate()
                .map(|(i, (s, p))| {
                    let said = if owner(*s, p) {
                        1.
                    } else if whose.is_empty() {
                        p.near(&self.sheets[*s], &["address".to_owned()])
                    } else {
                        p.near(&self.sheets[*s], &whose)
                    };
                    (said, i)
                })
                .collect();
            near.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let Some(&(said, at)) = near.first() else {
                return;
            };
            let rival = near.get(1).map_or(0., |n| n.0);
            let sure = if said >= 0.45 && said > rival + 0.1 {
                0.65
            } else if near.len() == 1 {
                0.6
            } else if said >= 0.45 {
                0.55
            } else {
                continue;
            };
            let (s, post) = &all[at];
            let sheet = &self.sheets[*s];
            for (i, part) in fields {
                let (field, _, inside) = &leaves[i];
                let lines = post.part(part);
                let words: Vec<usize> = lines.iter().flatten().copied().collect();
                let (true, Some(slot)) = (!words.is_empty(), data.pointer_mut(inside)) else {
                    continue;
                };
                let here = format!("{path}{inside}");
                // A value that runs past the address, or into it, gives way to it.
                let index: Vec<u32> = words.iter().map(|&w| sheet.words[w].index).collect();
                let old = self.found.iter().position(|f| f.path == here);
                let part_of = old.is_some_and(|o| {
                    let f = &self.found[o];
                    f.page == Some(sheet.number) && f.words.iter().any(|w| index.contains(w))
                });
                let gives_way = part_of && part == post::Part::Whole;
                if !(slot.is_null() || gives_way) {
                    continue;
                }
                let say = |line: &Vec<usize>| {
                    let text: Vec<&str> =
                        line.iter().map(|&w| sheet.words[w].text.as_str()).collect();
                    text.join(" ").trim_matches([',', ' ', ';']).to_owned()
                };
                let printed = lines.iter().map(say).collect::<Vec<_>>().join(", ");
                let Some(value) = value::meaning(field, &printed, &self.habits) else {
                    continue;
                };
                if sure < self.certain {
                    continue;
                }
                *slot = value;
                if let Some(o) = old {
                    self.found.remove(o);
                }
                let origin = index
                    .first()
                    .map(|&w| self.pages[*s].words[w as usize].origin);
                self.found.push(Found {
                    printed: Some(printed),
                    page: Some(sheet.number),
                    bbox: find::area(sheet, &words),
                    words: index,
                    place: Some(Place::Address),
                    origin,
                    ..Found::empty(here, Status::Found, sure)
                });
            }
        }
    }

    /// The tables of a region that hold records of these fields, in order.
    fn tables(&self, leaves: &Leaves<'_>, spread: bool, region: Region) -> Vec<rows::Mapping> {
        let mut out = self.mapped(leaves, spread, region, false);
        for run in self
            .mapped(leaves, spread, region, true)
            .chunk_by(|_, b| b.follows)
        {
            let count = |m: &rows::Mapping| m.columns.iter().flatten().count();
            let mine = count(&run[0]);
            let whole = mine == leaves.len() || mine == self.grids[run[0].grid].table.cols as usize;
            if run[0].sideways || (mine < 3 && !(whole && mine == 2)) {
                continue;
            }
            // Of a table and of aligned lines in one place, what explains more.
            let meets = |a: &rows::Mapping, b: &rows::Mapping| {
                let (a, b) = (&self.grids[a.grid], &self.grids[b.grid]);
                let shared = |p: f32, q: f32, r: f32, s: f32| q.min(s) - p.max(r);
                a.table.page == b.table.page
                    && shared(
                        a.bbox.x,
                        sheet::right(&a.bbox),
                        b.bbox.x,
                        sheet::right(&b.bbox),
                    ) > 0.
                    && shared(
                        a.bbox.y,
                        sheet::bottom(&a.bbox),
                        b.bbox.y,
                        sheet::bottom(&b.bbox),
                    ) > 0.
            };
            let rival = |m: &rows::Mapping| run.iter().any(|r| meets(r, m));
            // Lines across two columns of a page would replace several tables by one.
            // The values a reading gives.
            let worth = |m: &rows::Mapping| {
                let rows = rows::body(&self.grids[m.grid].table, m.from);
                let given = rows.flat_map(|r| &r.cells).filter(|c| {
                    m.columns.iter().zip(leaves.iter()).any(|(column, leaf)| {
                        column.is_some_and(|x| x.0 == c.col)
                            && !c.text.trim().is_empty()
                            && value::meaning(leaf.0, &c.text, &self.habits).is_some()
                    })
                });
                given.count()
            };
            let own: usize = run.iter().map(worth).sum();
            let rivals = || out.iter().filter(|m| rival(m));
            let theirs: usize = rivals().map(worth).sum();
            let better = match rivals().map(count).max() {
                None => true,
                Some(most) if most < mine => own * 5 >= theirs * 4,
                Some(most) => most == mine && own * 3 >= theirs * 4,
            };
            if !better {
                continue;
            }
            out.retain(|m| !rival(m));
            for m in run {
                let (page, y) = (self.grids[m.grid].table.page, self.grids[m.grid].bbox.y);
                let after = |o: &rows::Mapping| {
                    let g = &self.grids[o.grid];
                    (g.table.page, g.bbox.y) > (page, y)
                };
                let at = out.iter().position(after).unwrap_or(out.len());
                out.insert(at, m.clone());
            }
        }
        out
    }

    /// The maps of the tables the parser found, or of those that only stand in line.
    fn mapped(
        &self,
        leaves: &Leaves<'_>,
        spread: bool,
        region: Region,
        aligned: bool,
    ) -> Vec<rows::Mapping> {
        let lens = lens(leaves, &self.vocabulary);
        let own: Vec<(usize, Option<rows::Mapping>)> = self
            .grids
            .iter()
            .enumerate()
            .filter(|(i, g)| {
                g.aligned == aligned
                    && !self.denied.contains(i)
                    && region.holds(self.at(g.table.page), &g.bbox)
            })
            .map(|(i, g)| {
                (
                    i,
                    rows::map(&lens, g, i, &self.habits, &self.vocabulary, spread),
                )
            })
            .collect();
        let best = own
            .iter()
            .filter_map(|m| m.1.as_ref())
            .map(|m| m.score)
            .fold(0., f32::max);
        let mut out: Vec<rows::Mapping> = Vec::new();
        for (i, map) in own {
            // The sums below the records can look like records of their own.
            let summed = |m: &rows::Mapping| {
                out.last().is_some_and(|l| {
                    m.score <= l.score && rows::sums(&self.grids[l.grid], &self.grids[i])
                })
            };
            let map = map.filter(|m| m.score >= best * 0.6 && !summed(m));
            // A table without a header of its own goes on from the one before.
            let root = out
                .iter()
                .rev()
                .find(|m| !m.follows)
                .map(|m| &self.grids[m.grid]);
            let next = out
                .last()
                .filter(|m| !m.sideways)
                .zip(root)
                .and_then(|(m, root)| {
                    rows::follow(
                        &lens,
                        m,
                        root,
                        &self.grids[m.grid],
                        &self.grids[i],
                        i,
                        &self.habits,
                    )
                });
            match (map, next) {
                (Some(own), Some(next)) if next.score > own.score => out.push(next),
                (Some(own), _) => out.push(own),
                (None, Some(next)) => out.push(next),
                _ => {}
            }
        }
        out
    }

    /// `beside` says that a list of rows with a label of their own stands next to this one.
    fn list(&mut self, list: &Field, path: &str, data: &mut Value, region: Region, beside: bool) {
        let Kind::List(item) = &list.kind else { return };
        let Kind::Object(fields) = &item.kind else {
            if !matches!(item.kind, Kind::List(_)) {
                self.singles(list, item, path, data, region, beside);
            }
            return;
        };
        let (mut leaves, mut inner) = (vec![], vec![]);
        flatten(fields, "", &[], &mut leaves, &mut inner);
        let holds_records = inner
            .iter()
            .any(|(f, _, _)| matches!(&f.kind, Kind::List(i) if matches!(i.kind, Kind::Object(_))));
        let Value::Array(out) = data else { return };
        let candidates = self.gather(&leaves);
        let least = 2.max(leaves.len().div_ceil(4));
        let (full, blocks) = self.blocks(&leaves, &candidates, region);
        let kind = Item {
            item,
            leaves: &leaves,
            inner: &inner,
            candidates: &candidates,
            path,
        };
        // Captions that come again and again divide the document into records.
        let repeated = blocks.len() >= 2 && full >= 3.;
        if holds_records && !repeated {
            let regions = self.sections(&inner, region);
            if !regions.is_empty() {
                for region in regions {
                    self.record(&kind, out, region, 0);
                }
                return;
            }
        }
        if !holds_records {
            self.rows(item, &leaves, &inner, path, out, region);
        }
        if !out.is_empty() && !repeated {
            return;
        }
        if leaves.len() < 2 {
            return;
        }
        // An overview in a table and the details in blocks give the same records.
        let mut brief = std::mem::take(out);
        let split = self.found.len() - self.under(path);
        let mut said = self.found.split_off(split);
        if holds_records && repeated {
            self.rows(item, &leaves, &vec![], path, &mut brief, region);
            said = self.found.split_off(split);
        }
        for region in blocks {
            self.record(&kind, out, region, least);
        }
        if brief.is_empty() {
            // A single record printed as captions and values.
            if out.is_empty() {
                self.record(&kind, out, region, least);
            }
            return;
        }
        let given = |list: &[Value]| -> usize { list.iter().map(|r| values(r, &leaves)).sum() };
        if given(&brief) >= given(&out[..]) {
            std::mem::swap(&mut brief, out);
            let other = self.found.split_off(split);
            self.found.append(&mut said);
            said = other;
        }
        self.join(&leaves, path, out, &brief, said);
    }

    /// How many of the last things found lie under a path.
    fn under(&self, path: &str) -> usize {
        let inside = |f: &&Found| f.path.starts_with(path) && f.path[path.len()..].starts_with('/');
        self.found.iter().rev().take_while(inside).count()
    }

    /// Complete records with those of a second reading that share values with them.
    fn join(
        &mut self,
        leaves: &Leaves<'_>,
        path: &str,
        out: &mut [Value],
        other: &[Value],
        said: Vec<Found>,
    ) {
        let said: BTreeMap<String, Found> = said.into_iter().map(|f| (f.path.clone(), f)).collect();
        let mut used = vec![false; other.len()];
        // As many records in both, and nothing against a pair: by their order.
        let even = out.len() == other.len();
        for (i, record) in out.iter_mut().enumerate() {
            // Equal values speak for the pair, unequal ones against it.
            let alike = |o: &Value| -> i32 {
                let each = leaves
                    .iter()
                    .filter_map(|(_, _, at)| record.pointer(at).zip(o.pointer(at)));
                each.filter(|(a, b)| !a.is_null() && !b.is_null())
                    .map(|(a, b)| if a == b { 1 } else { -1 })
                    .sum()
            };
            let best = (0..other.len())
                .filter(|&j| !used[j])
                .map(|j| (alike(&other[j]), i.abs_diff(j), j))
                .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
            let Some((score, far, j)) = best else { break };
            if score < 1 && !(even && far == 0 && score == 0) {
                continue;
            }
            used[j] = true;
            for (_, _, at) in leaves {
                let theirs = other[j].pointer(at).filter(|v| !v.is_null());
                let (Some(theirs), Some(slot)) = (theirs, record.pointer_mut(at)) else {
                    continue;
                };
                if !slot.is_null() {
                    continue;
                }
                *slot = theirs.clone();
                if let Some(f) = said.get(&format!("{path}/{j}{at}")) {
                    let here = format!("{path}/{i}{at}");
                    self.found.retain(|f| f.path != here);
                    self.found.push(Found {
                        path: here,
                        ..f.clone()
                    });
                }
            }
        }
    }

    /// One record of a region, kept when it holds enough values.
    fn record(&mut self, kind: &Item<'_>, out: &mut Vec<Value>, region: Region, least: usize) {
        let Item {
            item,
            leaves,
            inner,
            candidates,
            path,
        } = *kind;
        let mut record = skeleton(item);
        let before = self.found.len();
        let at = format!("{path}/{}", out.len());
        let count = self.settle(leaves, candidates, &at, &mut record, region);
        if count < least {
            self.found.truncate(before);
            return;
        }
        self.filled(leaves, &at, &mut record, region);
        self.titled(leaves, &at, &mut record, region, true);
        self.posted(leaves, &at, &mut record, region);
        for (field, _, inside) in inner {
            if let Some(slot) = record.pointer_mut(inside) {
                self.list(
                    field,
                    &format!("{at}{inside}"),
                    slot,
                    region,
                    with_labels(inner),
                );
            }
        }
        if !blank(&record) {
            out.push(record);
        } else {
            self.found.truncate(before);
        }
    }

    /// Regions that each hold one table of an inner list, from the end of the
    /// table before.
    fn sections(&self, inner: &Leaves<'_>, region: Region) -> Vec<Region> {
        let mut starts: Vec<(usize, f32, f32)> = Vec::new();
        for (field, _, _) in inner {
            let Kind::List(item) = &field.kind else {
                continue;
            };
            let Kind::Object(fields) = &item.kind else {
                continue;
            };
            let (mut leaves, mut within) = (vec![], vec![]);
            flatten(fields, "", &[], &mut leaves, &mut within);
            for map in self.tables(&leaves, !within.is_empty(), region) {
                let grid = &self.grids[map.grid];
                if !map.follows {
                    starts.push((
                        self.at(grid.table.page),
                        grid.bbox.y,
                        sheet::bottom(&grid.bbox),
                    ));
                }
            }
        }
        starts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        starts.dedup();
        let ends: Vec<(usize, f32)> = starts.iter().map(|s| (s.0, s.2)).collect();
        (0..ends.len())
            .map(|i| Region {
                from: if i == 0 { region.from } else { ends[i - 1] },
                to: if i + 1 == ends.len() {
                    region.to
                } else {
                    ends[i]
                },
                x: region.x,
            })
            .collect()
    }

    /// Regions of records that repeat their captions down or across the page.
    fn blocks(
        &self,
        leaves: &Leaves<'_>,
        candidates: &[Candidate],
        region: Region,
    ) -> (f32, Vec<Region>) {
        let mut places: Vec<Vec<(usize, f32, f32)>> = vec![vec![]; leaves.len()];
        for c in candidates.iter().filter(|c| c.site.likeness >= 0.75) {
            let b = &self.sheets[c.site.sheet].words[c.site.words[0]].bbox;
            let place = (c.site.sheet, b.y, b.x);
            if region.holds(c.site.sheet, b) && !places[c.field].contains(&place) {
                places[c.field].push(place);
            }
        }
        for p in &mut places {
            p.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.total_cmp(&b.2))
            });
        }
        // The caption that divides the document into the fullest records: many
        // different captions in each part, and few of them twice.
        let mut best: Option<(f32, usize)> = None;
        for (f, anchors) in places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.len() >= 2 && p.len() <= 200)
        {
            let key = |p: &(usize, f32, f32)| (p.0, p.1);
            let mut full = 0.;
            for (_, other) in places.iter().enumerate().filter(|(g, _)| *g != f) {
                let mut counts = vec![0usize; anchors.len()];
                for p in other {
                    if let Some(i) = anchors.iter().rposition(|a| key(a) <= (p.0, p.1 + 3.)) {
                        counts[i] += 1;
                    }
                }
                full += counts
                    .iter()
                    .map(|&n| if n == 0 { 0. } else { 1. / n as f32 })
                    .sum::<f32>()
                    / anchors.len() as f32;
            }
            // Of two captions that divide it equally well, the upper one opens the part.
            let better = |b: (f32, usize)| {
                let same = places[b.1].len() == anchors.len();
                full > b.0 * 1.15
                    || (same && full > b.0 * 0.85 && key(&anchors[0]) < key(&places[b.1][0]))
                    || (!same && full > b.0 + 1e-3)
            };
            if full >= 1.5 && full >= 0.25 * leaves.len() as f32 && best.is_none_or(better) {
                best = Some((full, f));
            }
        }
        let Some((full, anchor)) = best else {
            return (0., vec![]);
        };
        let anchors = &places[anchor];
        let slack = 3.;
        let mut out = Vec::new();
        let mut lines: Vec<Vec<(usize, f32, f32)>> = Vec::new();
        for &a in anchors {
            match lines.last_mut() {
                Some(l) if l[0].0 == a.0 && (l[0].1 - a.1).abs() < slack => l.push(a),
                _ => lines.push(vec![a]),
            }
        }
        for (l, line) in lines.iter().enumerate() {
            let to = lines
                .get(l + 1)
                .map_or(region.to, |n| (n[0].0, n[0].1 - slack));
            for (i, a) in line.iter().enumerate() {
                let x = if line.len() == 1 {
                    region.x
                } else {
                    (
                        if i == 0 { region.x.0 } else { a.2 - slack },
                        line.get(i + 1).map_or(region.x.1, |n| n.2 - slack),
                    )
                };
                out.push(Region {
                    from: (a.0, a.1 - slack),
                    to,
                    x,
                });
            }
        }
        (full, out)
    }

    /// Records from the rows of tables.
    fn rows(
        &mut self,
        item: &Field,
        leaves: &Leaves<'_>,
        inner: &Leaves<'_>,
        path: &str,
        out: &mut Vec<Value>,
        region: Region,
    ) {
        // One inner list of single values takes the columns that nothing names.
        let mut spread = inner.iter().find_map(|(f, _, at)| match &f.kind {
            Kind::List(i) => Some((&**i, at.as_str())),
            _ => None,
        });
        // Of several inner lists, each has a column with its own header.
        let singles: Vec<(Field, Vec<&str>, String)> = inner
            .iter()
            .filter_map(|(f, over, at)| match &f.kind {
                Kind::List(i) if i.leaf() => {
                    let kind = i.kind.clone();
                    Some((
                        Field {
                            kind,
                            ..(*f).clone()
                        },
                        over.clone(),
                        at.clone(),
                    ))
                }
                _ => None,
            })
            .collect();
        let mut all = leaves.clone();
        if singles.len() > 1 {
            spread = None;
            all.extend(
                singles
                    .iter()
                    .map(|(f, over, at)| (f, over.clone(), at.clone())),
            );
        }
        let (plain, leaves) = (leaves, &all);
        let mut maps = self.tables(leaves, spread.is_some(), region);
        let lens = lens(leaves, &self.vocabulary);
        // Tables with one record per cell, with the cells that head their columns.
        let mut crossed: Vec<Option<(rows::Crossed, Vec<Cell>)>> = Vec::new();
        for map in &mut maps {
            let grid = &self.grids[map.grid];
            let mut own = None;
            if !map.sideways && !map.follows && inner.is_empty() {
                own = rows::crossed(&lens, grid);
            }
            if let Some(x) = &mut own {
                // What another field takes by its own header is no cell of the cross.
                let other = |c: u32| {
                    let mut all = map.columns.iter().enumerate();
                    all.any(|(f, m)| f != x.head && f != x.value && m.is_some_and(|m| m.0 == c))
                };
                x.columns.retain(|&c| !other(c));
            }
            let own = own.filter(|x| x.columns.len() >= 2).and_then(|x| {
                let heads: Option<Vec<Cell>> = x
                    .columns
                    .iter()
                    .map(|&c| {
                        let [r, col] = *grid.table.columns[c as usize].header_cells.last()?;
                        rows::cell(grid.table.records.get(r as usize)?, col).cloned()
                    })
                    .collect();
                Some((x, heads?))
            });
            if let Some((x, _)) = &own {
                map.columns[x.head] = None;
                map.columns[x.value] = None;
            }
            crossed.push(own);
        }
        let mut fresh = Vec::new();
        // Record, table and first row.
        let mut places: Vec<(usize, usize, u32)> = Vec::new();
        // A single table is no section of anything: what stands above it is its title.
        let several = maps.iter().filter(|m| !m.follows).count() > 1;
        for (map, crossed) in maps.iter().zip(&crossed) {
            let grid = &self.grids[map.grid];
            let table = &grid.table;
            if map.sideways {
                for col in map.from..table.cols {
                    let mut record = skeleton(item);
                    let mut any = 0;
                    for (k, ((field, _, at), mapped)) in leaves.iter().zip(&map.columns).enumerate()
                    {
                        let Some((row, strength)) = *mapped else {
                            continue;
                        };
                        let Some(cell) =
                            rows::cell(&table.records[row as usize], col).filter(|c| c.col > 0)
                        else {
                            continue;
                        };
                        let caption = rows::cell(&table.records[row as usize], 0)
                            .map(|c| c.text.clone())
                            .unwrap_or_default();
                        any += usize::from(self.give(
                            k >= plain.len(),
                            Goal {
                                field,
                                at,
                                path: &format!("{path}/{}", out.len()),
                            },
                            Entry {
                                cell,
                                table,
                                caption,
                                strength,
                            },
                            &mut record,
                            &mut fresh,
                        ));
                    }
                    if any > 0 {
                        out.push(record);
                    }
                }
                continue;
            }
            let rows::Starts {
                rows: starts,
                label,
                typed,
            } = rows::starts(&lens, grid, map);
            let above = match rows::band(table) {
                Some(band) => Some(band.clone()),
                None if several => self.heading(table, &grid.bbox, region),
                None => None,
            };
            let first = fresh.len();
            let mapped = map.columns.iter().flatten().count() as f32;
            let share = mapped / leaves.len().max(1) as f32;
            // Columns that no field takes and that hold anything at all.
            let open_columns: Vec<u32> = (0..table.cols)
                .filter(|&col| !map.columns.iter().flatten().any(|c| c.0 == col))
                .filter(|&col| rows::holds(table, map.from, col))
                .collect();
            let mut open = map.follows && !out.is_empty();
            let rows: Vec<&records::Row> = match crossed {
                Some(_) => rows::lines(table, map.from).collect(),
                None => rows::body(table, map.from).collect(),
            };
            for row in rows {
                if starts.as_ref().is_some_and(|s| !s.contains(&row.row)) {
                    // The row goes on with the record above it.
                    let here = format!("{path}/{}", out.len().saturating_sub(1));
                    if let Some(last) = out.last_mut().filter(|_| open) {
                        for (k, ((field, _, at), mapped)) in
                            leaves.iter().zip(&map.columns).enumerate()
                        {
                            let free = last
                                .pointer(at)
                                .is_some_and(|v| v.is_null() || v.is_array());
                            if let Some((col, strength)) = mapped.filter(|_| free)
                                && let Some(cell) = row.cells.iter().find(|c| c.col == col)
                            {
                                let title = table.columns[col as usize].path.join(" / ");
                                self.give(
                                    k >= plain.len(),
                                    Goal {
                                        field,
                                        at,
                                        path: &here,
                                    },
                                    Entry {
                                        cell,
                                        table,
                                        caption: title,
                                        strength,
                                    },
                                    last,
                                    &mut fresh,
                                );
                            }
                        }
                    }
                    continue;
                }
                // A row without any of the values that the other rows give is a
                // heading, a remark or the rest of a wrapped line.
                let given = |col: &u32| {
                    row.cells
                        .iter()
                        .any(|c| c.col == *col && !c.text.trim().is_empty())
                };
                if starts.is_none() && typed.len() >= 2 && !typed.iter().any(given) {
                    continue;
                }
                open = true;
                places.push((out.len(), map.grid, row.row));
                let mut record = skeleton(item);
                let mut any = 0;
                let here = format!("{path}/{}", out.len());
                let title = |col: u32| table.columns[col as usize].path.join(" / ");
                let mut seen: Vec<u32> = Vec::new();
                for (k, ((field, _, at), mapped)) in leaves.iter().zip(&map.columns).enumerate() {
                    let Some((col, strength)) = *mapped else {
                        continue;
                    };
                    let Some(cell) = rows::cell(row, col) else {
                        continue;
                    };
                    // A counted label, Comp 2, is the name of the record.
                    if starts.is_some() && label == Some(cell.col) {
                        continue;
                    }
                    // A merged cell gives its value once.
                    if !seen.contains(&cell.col) {
                        seen.push(cell.col);
                        any += usize::from(self.give(
                            k >= plain.len(),
                            Goal {
                                field,
                                at,
                                path: &here,
                            },
                            Entry {
                                cell,
                                table,
                                caption: title(col),
                                strength,
                            },
                            &mut record,
                            &mut fresh,
                        ));
                    }
                }
                if let Some((single, at)) = spread {
                    let mut values = Vec::new();
                    for &col in &open_columns {
                        let cell = row
                            .cells
                            .iter()
                            .find(|c| c.col == col)
                            .filter(|c| !c.text.trim().is_empty());
                        let mut value = Value::Null;
                        if let Some(cell) = cell {
                            any += usize::from(self.put(
                                Goal {
                                    field: single,
                                    at: "",
                                    path: &format!("{here}{at}/{}", values.len()),
                                },
                                Entry {
                                    cell,
                                    table,
                                    caption: title(col),
                                    strength: 0.7,
                                },
                                &mut value,
                                &mut fresh,
                            ));
                        }
                        values.push(value);
                    }
                    if let Some(slot) = record.pointer_mut(at) {
                        *slot = Value::Array(values);
                    }
                }
                if let Some(col) = label.filter(|_| starts.is_some())
                    && let Some(cell) = row.cells.iter().find(|c| c.col == col)
                {
                    let said = text::tokens(&cell.text);
                    let own = plain.iter().zip(&map.columns).find(|((f, _, _), m)| {
                        m.is_none() && text::tokens(&f.name).iter().any(|t| said.contains(t))
                    });
                    if let Some(((field, _, at), _)) = own {
                        let none = String::new();
                        self.put(
                            Goal {
                                field,
                                at,
                                path: &here,
                            },
                            Entry {
                                cell,
                                table,
                                caption: none,
                                strength: 0.7,
                            },
                            &mut record,
                            &mut fresh,
                        );
                    }
                    any += 1;
                }
                if any == 0 {
                    places.pop();
                    continue;
                }
                self.units(leaves, map, &here, &mut record, &mut fresh);
                // What the row does not say, the section above it may.
                if let Some(above) = rows::section(table, row).or_else(|| above.clone()) {
                    for ((field, _, at), mapped) in plain.iter().zip(&map.columns) {
                        let asks = text::tokens(&field.name)
                            .iter()
                            .any(|t| matches!(t.as_str(), "section" | "category" | "group"));
                        if mapped.is_none() && asks {
                            self.put(
                                Goal {
                                    field,
                                    at,
                                    path: &here,
                                },
                                Entry {
                                    cell: &above,
                                    table,
                                    caption: String::new(),
                                    strength: 0.6,
                                },
                                &mut record,
                                &mut fresh,
                            );
                        }
                    }
                }
                if let Some((x, heads)) = crossed {
                    let own: Vec<Found> = {
                        let mine = |f: &Found| {
                            f.path
                                .strip_prefix(&here)
                                .is_some_and(|rest| rest.starts_with('/'))
                        };
                        let start = fresh.iter().rposition(|f| !mine(f)).map_or(0, |i| i + 1);
                        fresh.split_off(start)
                    };
                    places.pop();
                    for (&col, head) in x.columns.iter().zip(heads) {
                        let Some(cell) = row.cells.iter().find(|c| c.col == col) else {
                            continue;
                        };
                        let there = format!("{path}/{}", out.len());
                        let mut one = record.clone();
                        let before = fresh.len();
                        let (field, _, at) = &leaves[x.value];
                        let given = self.put(
                            Goal {
                                field,
                                at,
                                path: &there,
                            },
                            Entry {
                                cell,
                                table,
                                caption: title(col),
                                strength: 0.8,
                            },
                            &mut one,
                            &mut fresh,
                        );
                        if !given {
                            fresh.truncate(before);
                            continue;
                        }
                        let (field, _, at) = &leaves[x.head];
                        let none = String::new();
                        self.put(
                            Goal {
                                field,
                                at,
                                path: &there,
                            },
                            Entry {
                                cell: head,
                                table,
                                caption: none,
                                strength: 0.8,
                            },
                            &mut one,
                            &mut fresh,
                        );
                        fresh.extend(own.iter().map(|f| Found {
                            path: format!("{there}{}", &f.path[here.len()..]),
                            ..f.clone()
                        }));
                        places.push((out.len(), map.grid, row.row));
                        out.push(one);
                    }
                    continue;
                }
                out.push(record);
            }
            for said in fresh[first..]
                .iter_mut()
                .filter(|f: &&mut Found| f.signals.len() == 11)
            {
                said.signals[2] = share;
                said.signals[9] = f32::from(u8::from(map.follows));
            }
        }
        self.found.append(&mut fresh);
        self.captioned(plain, &maps, &places, path, out);
    }

    /// The band or the heading above a table, as the cell it would be.
    /// What the document says of itself without a caption, where none was found.
    fn uncaptioned(&mut self, leaves: &Leaves<'_>, path: &str, data: &mut Value) {
        let total = leaves.iter().find_map(|(field, _, at)| {
            let here = format!("{path}{at}");
            let found = self.found.iter().find(|f| f.path == here)?;
            let known = sums::total(&field.name) && found.status == Status::Found;
            let sheet = found.page.filter(|_| known).map(|p| self.at(p))?;
            let words = self.sheets[sheet].words.iter().enumerate();
            let held = words.filter(|(_, w)| found.words.contains(&w.index));
            Some((sheet, held.map(|(i, _)| i).collect::<Vec<usize>>()))
        });
        for (field, _, at) in leaves {
            let Some(ask) = letter::asks(field) else {
                continue;
            };
            let here = format!("{path}{at}");
            let old = self.found.iter().position(|f| f.path == here);
            let held = old
                .map(|o| &self.found[o])
                .filter(|f| f.status == Status::Found);
            let held = held.map_or(0., |f| f.confidence);
            let Some(said) = letter::read(
                ask,
                field,
                &self.sheets,
                total.as_ref().map(|t| (t.0, &t.1[..])),
                &self.habits,
            ) else {
                continue;
            };
            // An equation or a check digit is more than a caption.
            let proved = said.sure >= 0.85;
            if !proved && (held >= 0.7 || said.sure <= held) || said.sure < self.certain {
                continue;
            }
            let sheet = &self.sheets[said.sheet];
            let words: Vec<&str> = said
                .words
                .iter()
                .map(|&w| sheet.words[w].text.as_str())
                .collect();
            let printed = words.join(" ");
            let value = match said.meaning {
                Some(meaning) => Value::String(meaning),
                None => match value::meaning(field, &printed, &self.habits) {
                    Some(value) => value,
                    None => continue,
                },
            };
            let Some(slot) = data.pointer_mut(at) else {
                continue;
            };
            *slot = value;
            let index: Vec<u32> = said.words.iter().map(|&w| sheet.words[w].index).collect();
            let origin = index
                .first()
                .map(|&w| self.pages[said.sheet].words[w as usize].origin);
            let found = Found {
                printed: Some(printed),
                page: Some(sheet.number),
                bbox: find::area(sheet, &said.words),
                words: index,
                place: Some(Place::Heading),
                origin,
                ..Found::empty(here, Status::Found, said.sure)
            };
            match old {
                Some(o) => self.found[o] = found,
                None => self.found.push(found),
            }
        }
    }

    fn heading(&self, table: &records::Table, bbox: &Rect, region: Region) -> Option<Cell> {
        if let Some(band) = rows::band(table) {
            return Some(band.clone());
        }
        let sheet = self.at(table.page);
        let over = |e: &&&Element| {
            e.page == table.page
                && e.role != Role::Title
                && region.holds(sheet, &e.bbox)
                && e.bbox.y < bbox.y + 2.
                && e.bbox.x < bbox.x + bbox.w
                && e.bbox.x + e.bbox.w > bbox.x
        };
        let title = self
            .titles
            .iter()
            .filter(over)
            .max_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y))?;
        // The largest heading, printed first, is the title of the document.
        if let [first, rest @ ..] = &self.titles[..]
            && std::ptr::eq(*first, *title)
            && !rest.is_empty()
            && rest.iter().all(|t| t.font_size < first.font_size)
        {
            return None;
        }
        // Another table between them has the heading for itself.
        let taken = self.grids.iter().any(|g| {
            !g.aligned
                && g.table.page == table.page
                && g.bbox.y > title.bbox.y
                && g.bbox.y + g.bbox.h < bbox.y
                && g.bbox.x < bbox.x + bbox.w
                && g.bbox.x + g.bbox.w > bbox.x
        });
        // A numbered title belongs to one table: Table 3. A heading holds until the next.
        let one = title.text.split_whitespace().take(2).any(|w| {
            let w = w.trim_matches(['.', ':']);
            !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit())
        });
        (!(taken && one)).then(|| Cell {
            text: title.text.clone(),
            bbox: title.bbox,
            words: title.words.clone(),
            row: 0,
            col: 0,
            rowspan: 1,
            colspan: 1,
            header: true,
            spans: vec![],
        })
    }

    /// Fields that no column gives, by their captions inside the rows of each
    /// record: VIN: and Stock #: in a cell of several lines.
    fn captioned(
        &mut self,
        leaves: &Leaves<'_>,
        maps: &[rows::Mapping],
        places: &[(usize, usize, u32)],
        path: &str,
        out: &mut [Value],
    ) {
        let mapped = |grid: usize, f: usize| {
            maps.iter()
                .any(|m| m.grid == grid && m.columns[f].is_some())
        };
        let free: Vec<usize> = (0..leaves.len())
            .filter(|&f| places.iter().any(|p| !mapped(p.1, f)))
            .collect();
        if free.is_empty() || places.is_empty() {
            return;
        }
        let some: Leaves<'_> = free.iter().map(|&f| leaves[f].clone()).collect();
        let candidates: Vec<Candidate> = self
            .gather(&some)
            .into_iter()
            .filter(|c| !c.value.is_empty() && c.site.likeness >= 0.8 && c.site.colon)
            .collect();
        for (i, &(record, grid, row)) in places.iter().enumerate() {
            let (g, sheet) = (&self.grids[grid], self.at(self.grids[grid].table.page));
            let top = |row: u32| {
                let cells = g.table.records.iter().find(|r| r.row == row)?;
                let print = cells.cells.iter().filter(|c| !c.text.trim().is_empty());
                print.map(|c| c.bbox.y).min_by(f32::total_cmp)
            };
            let next = places
                .get(i + 1)
                .filter(|n| n.1 == grid)
                .and_then(|n| top(n.2));
            let region = Region {
                from: (sheet, top(row).unwrap_or(g.bbox.y) - 1.),
                to: (sheet, next.unwrap_or(g.bbox.y + g.bbox.h + 1.) - 1.),
                x: (g.bbox.x - 1., g.bbox.x + g.bbox.w + 1.),
            };
            let inside = |c: &&Candidate| {
                let sheet = &self.sheets[c.site.sheet];
                region.holds(c.site.sheet, &sheet.words[c.site.words[0]].bbox)
            };
            let own: Vec<Candidate> = candidates.iter().filter(inside).cloned().collect();
            if own.is_empty() {
                continue;
            }
            let here = format!("{path}/{record}");
            let mut filled = out[record].clone();
            let before = self.found.len();
            self.settle(&some, &own, &here, &mut filled, region);
            for said in self.found.split_off(before) {
                let at = &said.path[here.len()..];
                let empty = out[record].pointer(at).is_some_and(Value::is_null);
                if said.status == Status::Found && empty {
                    if let (Some(slot), Some(v)) = (out[record].pointer_mut(at), filled.pointer(at))
                    {
                        *slot = v.clone();
                    }
                    self.found.retain(|f| f.path != said.path);
                    self.found.push(said);
                }
            }
        }
    }

    /// The words among some that make up a print. All of them when one is missing.
    fn saying(&self, page: u32, words: &[u32], print: &str) -> Vec<u32> {
        let all = &self.pages[self.at(page)].words;
        let mut left = words.to_vec();
        let mut out = Vec::new();
        for part in print.split_whitespace() {
            let same = |&w: &u32| all.get(w as usize).is_some_and(|w| w.text.trim() == part);
            match left.iter().position(same) {
                Some(i) => out.push(left.remove(i)),
                None => return words.to_vec(),
            }
        }
        out
    }

    /// Give the content of a cell to a field, or to a list of single values, which
    /// it goes on with: 0.35% 0.125%.
    fn give(
        &self,
        many: bool,
        goal: Goal<'_>,
        entry: Entry<'_>,
        record: &mut Value,
        said: &mut Vec<Found>,
    ) -> bool {
        if !many {
            return self.put(goal, entry, record, said);
        }
        let Goal { field, at, path } = goal;
        let Entry { cell, table, .. } = entry;
        let parts: Vec<&str> = cell.text.split_whitespace().collect();
        let digits = |p: &&str| p.chars().any(|c| c.is_ascii_digit());
        let apart = parts.len() > 1
            && parts.iter().all(digits)
            && parts
                .iter()
                .all(|p| value::meaning(field, p, &self.habits).is_some());
        let cells: Vec<Cell> = if apart {
            let mut left = cell.words.clone();
            let one = |p: &&str| {
                let words = self.saying(table.page, &left, p);
                if words.len() < left.len() {
                    left.retain(|w| !words.contains(w));
                }
                Cell {
                    text: (*p).to_owned(),
                    words,
                    ..cell.clone()
                }
            };
            parts.iter().map(one).collect()
        } else {
            vec![cell.clone()]
        };
        let mut any = false;
        for cell in &cells {
            let held = record
                .pointer(at)
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let here = format!("{path}{at}/{held}");
            let mut one = Value::Null;
            let goal = Goal {
                at: "",
                path: &here,
                ..goal
            };
            let entry = Entry {
                cell,
                ..entry.clone()
            };
            if self.put(goal, entry, &mut one, said)
                && let Some(Value::Array(list)) = record.pointer_mut(at)
            {
                list.push(one);
                any = true;
            }
        }
        any
    }

    /// Write one cell into a record. True when it held a value of the field.
    fn put(
        &self,
        goal: Goal<'_>,
        entry: Entry<'_>,
        record: &mut Value,
        said: &mut Vec<Found>,
    ) -> bool {
        let Goal { field, at, path } = goal;
        let Entry {
            cell,
            table,
            caption,
            strength,
        } = entry;
        let mut printed = trimmed(&cell.text);
        let mut words = cell.words.clone();
        // Source: Autotrader in the column Source.
        if let Some((own, rest)) = printed.split_once(':')
            && !rest.trim().is_empty()
        {
            let said = text::tokens(own);
            let names = text::tokens(&field.name);
            let title = text::tokens(&caption);
            if (1..=4).contains(&said.len())
                && said.iter().all(|t| names.contains(t) || title.contains(t))
            {
                printed = rest.trim();
                words = self.saying(table.page, &cell.words, printed);
            }
        }
        let printed = printed.to_owned();
        if printed.is_empty() {
            return false;
        }
        // The columns were accepted as a whole; what is left is how well one is named.
        let confidence = (0.5 + 0.8 * (strength - 0.42)).clamp(0.5, 0.98);
        // A cell that swallowed its neighbours is no value.
        let meaning = value::meaning(field, &printed, &self.habits)
            .filter(|_| cell.words.len() <= 80 && confidence >= self.certain);
        let status = if meaning.is_some() {
            Status::Found
        } else {
            Status::Unsure
        };
        let disputed = rows::disputed(table, cell);
        said.push(Found {
            review: disputed
                .then(|| "total_disagrees".into())
                .into_iter()
                .collect(),
            printed: Some(printed),
            page: Some(table.page),
            bbox: Some(cell.bbox),
            words,
            caption: Some(caption).filter(|c| !c.is_empty()),
            place: Some(Place::Cell),
            origin: Some(table.origin),
            signals: self.grasp(cell, table, strength),
            ..Found::empty(format!("{path}{at}"), status, confidence)
        });
        if let Some(v) = meaning
            && let Some(slot) = record.pointer_mut(at)
        {
            *slot = v;
            return true;
        }
        false
    }

    /// Units that stand behind their value in one cell, 70 kW, when the schema
    /// asks for both.
    fn units(
        &self,
        leaves: &Leaves<'_>,
        map: &rows::Mapping,
        here: &str,
        record: &mut Value,
        said: &mut Vec<Found>,
    ) {
        let rest = |name: &str, word: &str| {
            let mut tokens = text::tokens(name);
            let at = tokens.iter().position(|t| t == word)?;
            tokens.remove(at);
            Some(tokens)
        };
        for (u, (unit, _, unit_at)) in leaves.iter().enumerate() {
            let Some(asked) = rest(&unit.name, "unit").filter(|_| map.columns[u].is_none()) else {
                continue;
            };
            let value = leaves
                .iter()
                .find(|(f, _, _)| rest(&f.name, "value").is_some_and(|t| t == asked));
            let Some((value, _, value_at)) = value else {
                continue;
            };
            let path = format!("{here}{value_at}");
            let Some(found) = said
                .iter()
                .rposition(|f| f.path == path && f.status == Status::Found)
            else {
                continue;
            };
            let printed = said[found].printed.clone().unwrap_or_default();
            let words: Vec<&str> = printed.split_whitespace().collect();
            let figure = |w: &&&str| {
                w.chars().any(|c| c.is_ascii_digit()) && !w.chars().any(char::is_alphabetic)
            };
            let figures = words.iter().take_while(figure).count();
            let named = words.len() - figures;
            if figures == 0
                || !(1..=3).contains(&named)
                || words[figures..]
                    .iter()
                    .any(|w| w.chars().any(|c| c.is_ascii_digit()))
            {
                continue;
            }
            let (number, name) = (words[..figures].join(" "), words[figures..].join(" "));
            let source = said[found].words.clone();
            let apart = source.len() == words.len();
            for (field, at, text, own) in [
                (*value, value_at, number, 0..figures),
                (*unit, unit_at, name, figures..words.len()),
            ] {
                let Some(v) = value::meaning(field, &text, &self.habits) else {
                    continue;
                };
                let Some(slot) = record.pointer_mut(at) else {
                    continue;
                };
                *slot = v;
                let mut entry = said[found].clone();
                entry.path = format!("{here}{at}");
                entry.printed = Some(text);
                if apart {
                    entry.words = source[own].to_vec();
                }
                if entry.path == path {
                    said[found] = entry
                } else {
                    said.push(entry)
                }
            }
        }
    }

    /// What speaks for and against the value of a cell. How much of the record the
    /// table explains is added once all its rows are read.
    fn grasp(&self, cell: &Cell, table: &records::Table, strength: f32) -> Vec<f32> {
        let flag = |b: bool| f32::from(u8::from(b));
        vec![
            1.,
            strength,
            0.,
            flag(table.origin != Origin::Native),
            flag(table.header_rows > 0),
            flag(cell.text.chars().any(|c| c.is_ascii_digit())),
            flag(cell.words.len() > 12),
            flag(cell.colspan > 1),
            (table.rows as f32).ln(),
            0.,
            self.doubt(self.at(table.page), &cell.words),
        ]
    }

    /// A list of single values: the headers of a table when it asks for them, a
    /// column that carries its name, or what follows its caption.
    fn singles(
        &mut self,
        list: &Field,
        item: &Field,
        path: &str,
        data: &mut Value,
        region: Region,
        beside: bool,
    ) {
        let one = Field {
            kind: item.kind.clone(),
            ..list.clone()
        };
        let leaves: Leaves<'_> = vec![(&one, vec![], String::new())];
        let Value::Array(out) = data else { return };
        let mut fresh = Vec::new();
        let words = text::tokens(&list.name);
        if words.iter().any(|t| t == "column") || words.iter().any(|t| t == "header") {
            let grid = self
                .grids
                .iter()
                .find(|g| !g.aligned && region.holds(self.at(g.table.page), &g.bbox));
            let named = beside || grid.is_some_and(rows::names_rows);
            for column in grid
                .iter()
                .flat_map(|g| &g.table.columns)
                .filter(|c| !(c.path.is_empty() || named && c.col == 0))
                .filter(|c| grid.is_none_or(|g| rows::holds(&g.table, g.table.header_rows, c.col)))
            {
                let table = &grid.expect("a column has a table").table;
                let cells: Vec<&Cell> = column
                    .header_cells
                    .iter()
                    .filter_map(|[r, c]| {
                        table
                            .records
                            .get(*r as usize)?
                            .cells
                            .iter()
                            .find(|x| x.col == *c)
                    })
                    .collect();
                let printed = column.path.join(" / ");
                fresh.push(Found {
                    printed: Some(printed.clone()),
                    page: Some(table.page),
                    bbox: cells
                        .iter()
                        .map(|c| c.bbox)
                        .reduce(|a, b| sheet::union(a, &b)),
                    words: cells.iter().flat_map(|c| c.words.iter().copied()).collect(),
                    place: Some(Place::Cell),
                    origin: Some(table.origin),
                    ..Found::empty(format!("{path}/{}", out.len()), Status::Found, 0.7)
                });
                out.push(Value::String(printed));
            }
            self.found.append(&mut fresh);
            return;
        }
        for map in self.tables(&leaves, false, region) {
            let Some((col, strength)) = map.columns[0].filter(|c| c.1 >= 0.7 && !map.sideways)
            else {
                continue;
            };
            let table = &self.grids[map.grid].table;
            for cell in rows::body(table, map.from).filter_map(|r| rows::cell(r, col)) {
                let mut value = Value::Null;
                if self.put(
                    Goal {
                        field: &one,
                        at: "",
                        path: &format!("{path}/{}", out.len()),
                    },
                    Entry {
                        cell,
                        table,
                        caption: table.columns[col as usize].path.join(" / "),
                        strength,
                    },
                    &mut value,
                    &mut fresh,
                ) {
                    out.push(value);
                }
            }
        }
        self.found.append(&mut fresh);
        if !out.is_empty() {
            return;
        }
        // Caption: one, two, three
        let whole = Field {
            kind: Kind::Text,
            ..one.clone()
        };
        let leaves: Leaves<'_> = vec![(&whole, vec![], String::new())];
        let candidates = self.gather(&leaves);
        let before = self.found.len();
        let mut value = Value::Null;
        self.settle(&leaves, &candidates, path, &mut value, region);
        let said = self.found.split_off(before).pop();
        if let (Value::String(text), Some(said)) = (value, said) {
            let apart = if text.contains(';') { ';' } else { ',' };
            for part in text.split(apart).map(str::trim).filter(|p| !p.is_empty()) {
                if let Some(v) = value::meaning(&one, part, &self.habits) {
                    self.found.push(Found {
                        path: format!("{path}/{}", out.len()),
                        printed: Some(part.into()),
                        offers: vec![],
                        ..said.clone()
                    });
                    out.push(v);
                }
            }
        }
    }
}

fn lens<'a>(leaves: &Leaves<'a>, vocabulary: &sheet::Vocabulary) -> Lens<'a> {
    let wanted: Vec<_> = leaves
        .iter()
        .map(|(f, around, _)| (*f, around.clone()))
        .collect();
    Lens::new(&wanted, vocabulary)
}

/// How many of its single values a record gives.
fn values(record: &Value, leaves: &Leaves<'_>) -> usize {
    leaves
        .iter()
        .filter(|(_, _, at)| record.pointer(at).is_some_and(|v| !v.is_null()))
        .count()
}

fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(v) => v.iter().all(blank),
        Value::Object(o) => o.values().all(blank),
        _ => false,
    }
}

/// A part of the document in reading direction, and a range across the page.
#[derive(Clone, Copy)]
struct Region {
    from: (usize, f32),
    to: (usize, f32),
    x: (f32, f32),
}

impl Region {
    const ALL: Region = Region {
        from: (0, f32::MIN),
        to: (usize::MAX, f32::MAX),
        x: (f32::MIN, f32::MAX),
    };

    fn whole(&self) -> bool {
        self.from == Self::ALL.from && self.to == Self::ALL.to && self.x == Self::ALL.x
    }

    fn holds(&self, sheet: usize, b: &Rect) -> bool {
        let (y, x) = (b.y + b.h / 2., b.x + b.w / 2.);
        self.from <= (sheet, y) && (sheet, y) < self.to && self.x.0 <= x && x < self.x.1
    }
}

/// The number of a caption with the noun it belongs to, and the rest.
fn numbered_title(caption: &str) -> (Option<(String, &str)>, &str) {
    let mut parts = caption.splitn(3, char::is_whitespace);
    let (Some(noun), Some(number), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return (None, caption);
    };
    let plain = number.trim_end_matches(['.', ':', '-', '—', ')']);
    let numeral = plain.starts_with(|c: char| c.is_ascii_digit())
        || (plain.len() <= 5 && !plain.is_empty() && plain.chars().all(|c| "IVXLC".contains(c)));
    let known = [
        "table", "figure", "exhibit", "schedule", "chart", "appendix", "annex",
    ];
    let noun = noun.to_lowercase();
    if numeral && known.contains(&noun.as_str()) {
        (
            Some((noun, plain)),
            rest.trim_start_matches(['.', ':', '-', '—', ' ']),
        )
    } else {
        (None, caption)
    }
}

/// The lines of an address in one line, with the commas that the breaks stood for.
fn address(field: &Field, sheet: &sheet::Sheet, words: &[usize]) -> Option<String> {
    let asks = text::tokens(&field.name)
        .last()
        .is_some_and(|t| t == "address");
    if !asks || !matches!(field.kind, Kind::Text) {
        return None;
    }
    let mut lines: Vec<(usize, String)> = Vec::new();
    for &w in words {
        let word = &sheet.words[w];
        let line = sheet.segments[word.segment].line;
        match lines.last_mut() {
            Some(last) if last.0 == line => {
                last.1.push(' ');
                last.1.push_str(&word.text);
            }
            _ => lines.push((line, word.text.clone())),
        }
    }
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.1.trim().trim_end_matches(','))
        .collect();
    (lines.len() > 1).then(|| lines.join(", "))
}

/// Whether one of these lists holds rows with a label and a list of values. The
/// headers beside such a list name the values and not the labels.
fn with_labels(lists: &Leaves<'_>) -> bool {
    lists.iter().any(|(list, _, _)| match &list.kind {
        Kind::List(item) => {
            let fields = item.children();
            fields.iter().any(|f| matches!(f.kind, Kind::Text))
                && fields
                    .iter()
                    .any(|f| matches!(&f.kind, Kind::List(one) if one.leaf()))
        }
        _ => false,
    })
}

/// A printed text without the row of dots that leads the eye to the next column.
fn led(printed: &str) -> &str {
    let short = printed.trim_end_matches(|c: char| c == '.' || c == '…' || c.is_whitespace());
    let tail = printed[short.len()..]
        .chars()
        .filter(|&c| c == '.' || c == '…')
        .count();
    if tail >= 3 { short } else { printed }
}

/// A value without the marks that only separate it from its neighbours.
fn trimmed(printed: &str) -> &str {
    // A speck in front of a grouped number: .26-3839121.
    let speck = |s: &&str| {
        s.starts_with(|c: char| c.is_ascii_digit()) && s.contains('-') && !s.contains('.')
    };
    let printed = led(printed).trim();
    // Leaders in front of it belong to the line above: . . . . Widowed.
    let after = printed.trim_start_matches(['.', '·', '…', ' ']);
    let dots = printed[..printed.len() - after.len()].split_whitespace();
    let (runs, dots) = dots.fold((0, 0), |(r, n), run| (r + 1, n + run.chars().count()));
    let printed = if runs >= 2 || dots >= 3 {
        after
    } else {
        printed
    };
    printed
        .strip_prefix('.')
        .filter(speck)
        .unwrap_or(printed)
        .trim_end_matches([':', ';', '|'])
        .trim_start_matches([':', '|'])
        .trim()
        .trim_matches('_')
        .trim()
}

/// How many given values hold a word that is not among the words they point to.
/// The order may differ: a cell lists its words as the file does.
pub fn unsourced(report: &Report, pages: &BTreeMap<u32, Vec<String>>) -> usize {
    let plain = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    report
        .fields
        .iter()
        .filter(|f| f.status == Status::Found && f.element.is_none())
        .filter(|f| {
            let page = f.page.and_then(|p| pages.get(&p));
            let mut source: Vec<String> = f
                .words
                .iter()
                .filter_map(|&w| page?.get(w as usize))
                // A caption and its value can be one word: Total:12,50.
                .flat_map(|w| {
                    let parts = w.split([':', '：', '.']).filter(|p| p.len() < w.len());
                    std::iter::once(plain(w)).chain(parts.map(plain).collect::<Vec<_>>())
                })
                .collect();
            let printed = f.printed.as_deref().unwrap_or("");
            printed
                .split_whitespace()
                .map(plain)
                .filter(|w| !w.is_empty())
                .any(|word| {
                    if let Some(i) = source.iter().position(|s| *s == word) {
                        source.remove(i);
                        return false;
                    }
                    // A word broken at the end of a line stands there in two parts.
                    let broken = source
                        .windows(2)
                        .position(|p| word.strip_prefix(p[0].as_str()) == Some(p[1].as_str()));
                    broken.map(|i| source.drain(i..i + 2)).is_none()
                })
        })
        .count()
}
