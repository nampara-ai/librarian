//! Fill a schema from a parsed document by pointing. Every value is a run of
//! words that stand in the document; nothing is generated. A field without
//! sufficient evidence stays empty and says why.
mod choose;
mod find;
mod near;
mod rows;
mod shape;
mod sheet;
mod text;
mod value;

pub use choose::{CERTAIN, Chooser, Weights};
pub use find::{Candidate, FEATURES, Features, Lens, NAMES, Place};
pub use shape::{Field, Kind, read as read_shape};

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
            caption: None,
            place: None,
            confidence,
            origin: None,
            offers: vec![],
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Report {
    pub schema: String,
    pub source_blake3: String,
    pub data: Value,
    pub fields: Vec<Found>,
    /// Every value the captions point to, when asked for. For fitting a chooser.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<Claim>,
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
    habits: value::Habits,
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

/// Fill `shape` from the exact bytes of a parse layout written with word
/// positions.
pub fn extract(
    layout: &[u8],
    shape: &Field,
    chooser: &dyn Chooser,
    certain: f32,
    record: bool,
) -> Result<Report, String> {
    let input: Input = serde_json::from_slice(layout)
        .map_err(|e| format!("Expected a parse layout with words: {e}"))?;
    if input.document.schema != layout::SCHEMA {
        return Err("Unsupported parse layout".into());
    }
    if input.pages.is_empty() && input.document.stats.elements > 0 {
        return Err("The parse layout has no word positions. Parse again with --words".into());
    }
    let forms: Forms = serde_json::from_slice(layout).map_err(|e| e.to_string())?;
    fill(
        &DocumentInput {
            format: input.document.format.clone(),
            fonts: input.fonts,
            pages: input.pages,
            outline: vec![],
        },
        &input.document,
        &forms.document.fields,
        &input.source_blake3,
        shape,
        chooser,
        certain,
        record,
    )
}

pub fn fill(
    input: &DocumentInput,
    document: &layout::Document,
    answers: &[Answer],
    source: &str,
    shape: &Field,
    chooser: &dyn Chooser,
    certain: f32,
    record: bool,
) -> Result<Report, String> {
    let mut vocabulary = sheet::Vocabulary::default();
    let bold = |font: u32| input.fonts.get(font as usize).is_some_and(|f| f.bold);
    let mut sheets: Vec<_> = input
        .pages
        .iter()
        .map(|p| sheet::read(p, document, bold, &mut vocabulary))
        .collect();
    for sheet in &mut sheets {
        sheet.attach(answers, &mut vocabulary);
    }
    let habits = value::habits(
        sheets
            .iter()
            .flat_map(|s| s.words.iter().map(|w| w.text.as_str())),
    );
    let mut grids = Vec::new();
    let mut near: Vec<String> = Vec::new();
    for e in &document.elements {
        match e.role {
            Role::Heading | Role::Title => near = vec![e.text.clone()],
            Role::Caption => near.push(e.text.clone()),
            Role::Table => {
                if let Some(table) = records::of(e) {
                    grids.push(rows::grid(table, e.bbox, &near, &mut vocabulary));
                }
            }
            _ => {}
        }
        near.truncate(3);
    }
    let mut reader = Reader {
        sheets,
        pages: &input.pages,
        vocabulary,
        habits,
        grids,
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
        Kind::Object(fields) => reader.object(fields, "", &mut data, Region::ALL),
        Kind::List(_) => {
            data = Value::Array(vec![]);
            reader.list(shape, "", &mut data, Region::ALL, false);
        }
        _ => return Err("The schema must describe a record or a list of records".into()),
    }
    emptied(shape, &mut data);
    Ok(Report {
        schema: SCHEMA.into(),
        source_blake3: source.into(),
        data,
        fields: reader.found,
        claims: reader.claims,
    })
}

impl Reader<'_> {
    fn object(&mut self, fields: &[Field], path: &str, data: &mut Value, region: Region) {
        let (mut leaves, mut lists) = (vec![], vec![]);
        flatten(fields, "", &[], &mut leaves, &mut lists);
        let candidates = self.gather(&leaves);
        self.settle(&leaves, &candidates, path, data, region);
        self.titled(&leaves, path, data, region, false);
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
            self.denied
                .extend(owner.iter().filter(|o| o.1.1 != i).map(|o| *o.0));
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
        find::candidates(&lens, &self.sheets, &self.vocabulary, self.habits.comma)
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
        let scores: Vec<f32> = candidates
            .iter()
            .map(|c| self.chooser.score(&lens, c))
            .collect();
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
            .filter(|g| nearest && region.holds(self.at(g.table.page), &g.bbox))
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
                self.titles.iter().filter(inside).next_back()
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

    /// The tables of a region that hold records of these fields, in order.
    fn tables(&self, leaves: &Leaves<'_>, spread: bool, region: Region) -> Vec<rows::Mapping> {
        let lens = lens(leaves, &self.vocabulary);
        let own: Vec<(usize, Option<rows::Mapping>)> = self
            .grids
            .iter()
            .enumerate()
            .filter(|(i, g)| {
                !self.denied.contains(i) && region.holds(self.at(g.table.page), &g.bbox)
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
            let map = map.filter(|m| m.score >= best * 0.6);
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
        if holds_records {
            let regions = self.sections(&inner, region);
            if !regions.is_empty() {
                let candidates = self.gather(&leaves);
                for region in regions {
                    self.record(item, &leaves, &inner, &candidates, path, out, region, 0);
                }
                return;
            }
        } else {
            self.rows(item, &leaves, &inner, path, out, region);
            if !out.is_empty() {
                return;
            }
        }
        if leaves.len() < 2 {
            return;
        }
        let candidates = self.gather(&leaves);
        let least = 2.max(leaves.len().div_ceil(4));
        for region in self.blocks(&leaves, &candidates, region) {
            self.record(item, &leaves, &inner, &candidates, path, out, region, least);
        }
        // A single record printed as captions and values.
        if out.is_empty() {
            self.record(item, &leaves, &inner, &candidates, path, out, region, least);
        }
    }

    /// One record of a region, kept when it holds enough values.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        item: &Field,
        leaves: &Leaves<'_>,
        inner: &Leaves<'_>,
        candidates: &[Candidate],
        path: &str,
        out: &mut Vec<Value>,
        region: Region,
        least: usize,
    ) {
        let mut record = skeleton(item);
        let before = self.found.len();
        let at = format!("{path}/{}", out.len());
        let count = self.settle(leaves, candidates, &at, &mut record, region);
        if count < least {
            self.found.truncate(before);
            return;
        }
        self.titled(leaves, &at, &mut record, region, true);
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
    fn blocks(&self, leaves: &Leaves<'_>, candidates: &[Candidate], region: Region) -> Vec<Region> {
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
            if full >= 1.5
                && full >= 0.25 * leaves.len() as f32
                && best.is_none_or(|b| full > b.0 + 1e-3)
            {
                best = Some((full, f));
            }
        }
        let Some((_, anchor)) = best else {
            return vec![];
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
        out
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
        let spread = inner.iter().find_map(|(f, _, at)| match &f.kind {
            Kind::List(i) => Some((&**i, at.as_str())),
            _ => None,
        });
        let maps = self.tables(leaves, spread.is_some(), region);
        let lens = lens(leaves, &self.vocabulary);
        let mut fresh = Vec::new();
        for map in &maps {
            let grid = &self.grids[map.grid];
            let table = &grid.table;
            if map.sideways {
                for col in map.from..table.cols {
                    let mut record = skeleton(item);
                    let mut any = 0;
                    for ((field, _, at), mapped) in leaves.iter().zip(&map.columns) {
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
                        any += usize::from(self.put(
                            field,
                            at,
                            cell,
                            table,
                            caption,
                            strength,
                            &format!("{path}/{}", out.len()),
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
            let (starts, typed) = rows::starts(&lens, grid, map);
            // Columns that no field takes and that hold anything at all.
            let open_columns: Vec<u32> = (0..table.cols)
                .filter(|&col| !map.columns.iter().flatten().any(|c| c.0 == col))
                .filter(|&col| rows::holds(table, map.from, col))
                .collect();
            let mut open = map.follows && !out.is_empty();
            for row in rows::body(table, map.from) {
                if starts.as_ref().is_some_and(|s| !s.contains(&row.row)) {
                    // The row goes on with the record above it.
                    let here = format!("{path}/{}", out.len().saturating_sub(1));
                    if let Some(last) = out.last_mut().filter(|_| open) {
                        for ((field, _, at), mapped) in leaves.iter().zip(&map.columns) {
                            let free = last.pointer(at).is_some_and(Value::is_null);
                            if let Some((col, strength)) = mapped.filter(|_| free)
                                && let Some(cell) = row.cells.iter().find(|c| c.col == col)
                            {
                                let title = table.columns[col as usize].path.join(" / ");
                                self.put(
                                    field, at, cell, table, title, strength, &here, last,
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
                let mut record = skeleton(item);
                let mut any = 0;
                let here = format!("{path}/{}", out.len());
                let title = |col: u32| table.columns[col as usize].path.join(" / ");
                let mut seen: Vec<u32> = Vec::new();
                for ((field, _, at), mapped) in leaves.iter().zip(&map.columns) {
                    let Some((col, strength)) = *mapped else {
                        continue;
                    };
                    let Some(cell) = rows::cell(row, col) else {
                        continue;
                    };
                    // A merged cell gives its value once.
                    if !seen.contains(&cell.col) {
                        seen.push(cell.col);
                        any += usize::from(self.put(
                            field,
                            at,
                            cell,
                            table,
                            title(col),
                            strength,
                            &here,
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
                                single,
                                "",
                                cell,
                                table,
                                title(col),
                                0.7,
                                &format!("{here}{at}/{}", values.len()),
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
                if any == 0 {
                    continue;
                }
                self.units(leaves, map, &here, &mut record, &mut fresh);
                // What the row does not say, the section above it may.
                if let Some(above) = rows::section(table, row) {
                    for ((field, _, at), mapped) in leaves.iter().zip(&map.columns) {
                        let asks = text::tokens(&field.name)
                            .iter()
                            .any(|t| matches!(t.as_str(), "section" | "category" | "group"));
                        if mapped.is_none() && asks {
                            self.put(
                                field,
                                at,
                                &above,
                                table,
                                String::new(),
                                0.6,
                                &here,
                                &mut record,
                                &mut fresh,
                            );
                        }
                    }
                }
                out.push(record);
            }
        }
        self.found.append(&mut fresh);
    }

    /// Write one cell into a record. True when it held a value of the field.
    #[allow(clippy::too_many_arguments)]
    fn put(
        &self,
        field: &Field,
        at: &str,
        cell: &Cell,
        table: &records::Table,
        caption: String,
        strength: f32,
        path: &str,
        record: &mut Value,
        said: &mut Vec<Found>,
    ) -> bool {
        let printed = trimmed(&cell.text).to_owned();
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
        said.push(Found {
            printed: Some(printed),
            page: Some(table.page),
            bbox: Some(cell.bbox),
            words: cell.words.clone(),
            caption: Some(caption).filter(|c| !c.is_empty()),
            place: Some(Place::Cell),
            origin: Some(table.origin),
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
                .find(|g| region.holds(self.at(g.table.page), &g.bbox));
            let named = beside || grid.is_some_and(|g| rows::names_rows(g));
            for column in grid
                .iter()
                .flat_map(|g| &g.table.columns)
                .filter(|c| !c.path.is_empty() && !(named && c.col == 0))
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
                    &one,
                    "",
                    cell,
                    table,
                    table.columns[col as usize].path.join(" / "),
                    strength,
                    &format!("{path}/{}", out.len()),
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
        .filter(|f| f.status == Status::Found)
        .filter(|f| {
            let page = f.page.and_then(|p| pages.get(&p));
            let mut source: Vec<String> = f
                .words
                .iter()
                .filter_map(|&w| page?.get(w as usize))
                .map(|w| plain(w))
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
