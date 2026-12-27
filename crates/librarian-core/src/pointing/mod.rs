//! Fill a schema from a parsed document by pointing. Every value is a run of
//! words that stand in the document; nothing is generated. A field without
//! sufficient evidence stays empty and says why.
mod choose;
mod find;
mod rows;
mod shape;
mod sheet;
mod text;
mod value;

pub use choose::{Chooser, Weights};
pub use find::{Candidate, FEATURES, Features, Lens, NAMES, Place};
pub use shape::{Field, Kind, read as read_shape};

use crate::{
    layout::{self, DocumentInput, Origin, PageInput, Rect, Role},
    records,
};
use choose::Choice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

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
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Report {
    pub schema: String,
    pub source_blake3: String,
    pub data: Value,
    pub fields: Vec<Found>,
}

struct Reader<'a> {
    sheets: Vec<sheet::Sheet>,
    pages: &'a [PageInput],
    vocabulary: sheet::Vocabulary,
    habits: value::Habits,
    grids: Vec<rows::Grid>,
    chooser: &'a dyn Chooser,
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

/// Fill `shape` from the exact bytes of a parse layout written with word
/// positions.
pub fn extract(layout: &[u8], shape: &Field, chooser: &dyn Chooser) -> Result<Report, String> {
    let input: Input = serde_json::from_slice(layout)
        .map_err(|e| format!("Expected a parse layout with words: {e}"))?;
    if input.document.schema != layout::SCHEMA {
        return Err("Unsupported parse layout".into());
    }
    if input.pages.is_empty() && input.document.stats.elements > 0 {
        return Err("The parse layout has no word positions. Parse again with --words".into());
    }
    fill(
        &DocumentInput {
            format: input.document.format.clone(),
            fonts: input.fonts,
            pages: input.pages,
            outline: vec![],
        },
        &input.document,
        &input.source_blake3,
        shape,
        chooser,
    )
}

pub fn fill(
    input: &DocumentInput,
    document: &layout::Document,
    source: &str,
    shape: &Field,
    chooser: &dyn Chooser,
) -> Result<Report, String> {
    let mut vocabulary = sheet::Vocabulary::default();
    let bold = |font: u32| input.fonts.get(font as usize).is_some_and(|f| f.bold);
    let sheets: Vec<_> = input
        .pages
        .iter()
        .map(|p| sheet::read(p, document, bold, &mut vocabulary))
        .collect();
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
                    grids.push(rows::grid(table, &near, &mut vocabulary));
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
        chooser,
        found: vec![],
    };
    let mut data = skeleton(shape);
    match &shape.kind {
        Kind::Object(fields) => reader.object(fields, "", &mut data),
        Kind::List(_) => {
            data = Value::Array(vec![]);
            reader.list(shape, &[], "", &mut data);
        }
        _ => return Err("The schema must describe a record or a list of records".into()),
    }
    Ok(Report {
        schema: SCHEMA.into(),
        source_blake3: source.into(),
        data,
        fields: reader.found,
    })
}

impl Reader<'_> {
    fn object(&mut self, fields: &[Field], path: &str, data: &mut Value) {
        let (mut leaves, mut lists) = (vec![], vec![]);
        flatten(fields, "", &[], &mut leaves, &mut lists);
        self.scalars(&leaves, path, data, &|_, _| true);
        for (field, around, at) in lists {
            if let Some(slot) = data.pointer_mut(&at) {
                self.list(field, &around, &format!("{path}{at}"), slot);
            }
        }
    }

    /// Fill single values. Returns how many were found.
    fn scalars(
        &mut self,
        leaves: &Leaves<'_>,
        path: &str,
        data: &mut Value,
        within: &dyn Fn(usize, usize) -> bool,
    ) -> usize {
        let wanted: Vec<_> = leaves
            .iter()
            .map(|(f, around, _)| (*f, around.clone()))
            .collect();
        let lens = Lens::new(&wanted, &self.vocabulary);
        let candidates = find::candidates(
            &lens,
            &self.sheets,
            &self.vocabulary,
            self.habits.comma,
            within,
        );
        let mut count = 0;
        for ((field, _, at), choice) in
            leaves
                .iter()
                .zip(choose::choose(&lens, &candidates, self.chooser))
        {
            let (mut status, index, confidence) = match choice {
                Choice::Taken(i, p) => (Status::Found, Some(i), p),
                Choice::Blank(i, p) => (Status::Blank, Some(i), p),
                Choice::Unsure(i, p) => (Status::Unsure, Some(i), p),
                Choice::Absent => (Status::Absent, None, 0.),
            };
            let mut found = Found {
                path: format!("{path}{at}"),
                status,
                printed: None,
                page: None,
                bbox: None,
                words: vec![],
                caption: None,
                place: None,
                confidence,
                origin: None,
            };
            if let Some(c) = index.map(|i| &candidates[i]) {
                let sheet = &self.sheets[c.site.sheet];
                let say = |words: &[usize]| {
                    words
                        .iter()
                        .map(|&w| sheet.words[w].text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                found.page = Some(sheet.number);
                found.caption = Some(say(&c.site.words));
                found.place = Some(c.place);
                if status != Status::Blank && !c.value.is_empty() {
                    let printed = trimmed(&say(&c.value)).to_owned();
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
            self.found.push(found);
        }
        count
    }

    fn list(&mut self, list: &Field, around: &[&str], path: &str, data: &mut Value) {
        let Kind::List(item) = &list.kind else { return };
        let (mut leaves, mut inner) = (vec![], vec![]);
        match &item.kind {
            Kind::Object(fields) => flatten(fields, "", &[], &mut leaves, &mut inner),
            // A list of single values: one column of a table.
            Kind::List(_) => return,
            _ => leaves.push((&**item, vec![list.name.as_str()], String::new())),
        }
        let wanted: Vec<_> = leaves.iter().map(|(f, a, _)| (*f, a.clone())).collect();
        let lens = Lens::new(&wanted, &self.vocabulary);
        let mut maps: Vec<rows::Mapping> = self
            .grids
            .iter()
            .enumerate()
            .filter_map(|(i, g)| rows::map(&lens, g, i, &self.habits, &self.vocabulary))
            .collect();
        let best = maps.iter().map(|m| m.score).fold(0., f32::max);
        maps.retain(|m| m.score >= best * 0.6);
        let Value::Array(out) = data else { return };
        let (mut fresh, habits) = (Vec::new(), &self.habits);
        for map in &maps {
            let grid = &self.grids[map.grid];
            for row in rows::body(&grid.table) {
                let mut record = skeleton(item);
                let mut any = 0;
                let mut said = Vec::new();
                for ((field, _, at), column) in leaves.iter().zip(&map.columns) {
                    let Some((col, strength)) = *column else {
                        continue;
                    };
                    let Some(cell) = row
                        .cells
                        .iter()
                        .find(|c| c.col <= col && col < c.col + c.colspan)
                    else {
                        continue;
                    };
                    let printed = trimmed(&cell.text).to_owned();
                    if printed.is_empty() {
                        continue;
                    }
                    let meaning = value::meaning(field, &printed, habits);
                    let status = if meaning.is_some() {
                        Status::Found
                    } else {
                        Status::Unsure
                    };
                    if let Some(v) = meaning
                        && let Some(slot) = record.pointer_mut(at)
                    {
                        *slot = v;
                        any += 1;
                    }
                    said.push(Found {
                        path: format!("{path}/{}{at}", out.len()),
                        status,
                        printed: Some(printed),
                        page: Some(grid.table.page),
                        bbox: Some(cell.bbox),
                        words: cell.words.clone(),
                        caption: Some(grid.table.columns[col as usize].path.join(" / ")),
                        place: Some(Place::Cell),
                        confidence: strength.min(1.),
                        origin: Some(grid.table.origin),
                    });
                }
                if any > 0 {
                    out.push(record);
                    fresh.append(&mut said);
                }
            }
        }
        self.found.append(&mut fresh);
        // No table: a single record printed as captions and values.
        if out.is_empty() && leaves.len() >= 2 {
            let mut record = skeleton(item);
            let before = self.found.len();
            let mut around: Vec<&str> = around.to_vec();
            around.push(&list.name);
            let at = format!("{path}/0");
            let count = self.scalars(&leaves, &at, &mut record, &|_, _| true);
            if count >= 2 && count * 4 >= leaves.len() {
                out.push(record);
            } else {
                self.found.truncate(before);
            }
        }
    }
}

/// A value without the marks that only separate it from its neighbours.
fn trimmed(printed: &str) -> &str {
    printed
        .trim()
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
                    let at = source.iter().position(|s| *s == word);
                    at.map(|i| source.swap_remove(i)).is_none()
                })
        })
        .count()
}
