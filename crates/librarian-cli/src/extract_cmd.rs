//! `librarian extract`: documents and a schema in, records with their sources
//! out. Reading is that of `parse`; choosing values is `librarian_core::pointing`.
//! Both run on this computer.
use crate::parse_cmd::{self, Careful, Coordinates};
use anyhow::{Context, Result, bail};
use librarian_core::{
    layout::RenderOptions,
    pointing::{self, Example, Field, Found, Kind, Report, Status, Weights},
};
use librarian_native::{assets, parse};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    ops::Bound,
    path::{Path, PathBuf},
    time::Instant,
};

const LAYOUT: &str = ".layout.json";

pub struct Request<'a> {
    pub root: &'a Path,
    pub sources: &'a [PathBuf],
    pub shape: Option<Field>,
    /// A folder of an earlier run whose reports a person corrected.
    pub learn: Option<&'a Path>,
    pub output: Option<&'a Path>,
    pub recursive: bool,
    pub fast: bool,
    pub language: &'a str,
    pub certain: f32,
    pub jobs: Option<usize>,
    pub patience: u64,
    pub json: bool,
}

/// The schema from `--schema` or `--fields`. A file may hold a JSON Schema, an
/// example record or field names.
pub fn shape(schema: Option<&Path>, fields: Option<&str>) -> Result<Option<Field>> {
    let text = match (schema, fields) {
        (Some(path), _) => std::fs::read_to_string(path)
            .with_context(|| format!("Cannot read the schema {}", path.display()))?,
        (None, Some(names)) => names.to_owned(),
        (None, None) => return Ok(None),
    };
    pointing::read_shape(&text)
        .map(Some)
        .map_err(anyhow::Error::msg)
}

#[derive(Serialize)]
struct Line<'a> {
    document: &'a str,
    /// The parse layout, relative to the output folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<String>,
    #[serde(flatten)]
    report: &'a Report,
}

fn printed(line: &impl Serialize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    line.serialize(&mut serde_json::Serializer::with_formatter(
        &mut out,
        Coordinates,
    ))?;
    out.push(b'\n');
    Ok(out)
}

/// The documents of an earlier run: the data as it now stands in each report, and
/// the layout that the report names.
fn corrected(folder: &Path) -> Result<Vec<Example>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .with_context(|| format!("Cannot read {}", folder.display()))?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let mut report: Value = serde_json::from_slice(&std::fs::read(&path)?)
            .with_context(|| format!("{} is not JSON", path.display()))?;
        let Some(layout) = report.get("layout").and_then(Value::as_str) else {
            continue;
        };
        let layout = folder.join(layout);
        out.push(Example {
            layout: std::fs::read(&layout).with_context(|| {
                format!(
                    "Cannot read {}, which {} names",
                    layout.display(),
                    path.display()
                )
            })?,
            data: report["data"].take(),
        });
    }
    if out.is_empty() {
        bail!(
            "{} holds no report of an earlier `extract -o` run",
            folder.display()
        );
    }
    Ok(out)
}

fn is_layout(path: &Path) -> bool {
    path.to_string_lossy().ends_with(LAYOUT)
}

pub fn run(request: &Request<'_>) -> Result<u8> {
    let several = request.sources.len() > 1 || request.sources.first().is_some_and(|s| s.is_dir());
    if several && request.output.is_none() && !request.json {
        bail!("Several documents need an output folder (-o), or --json for one line per document");
    }
    let engines = request.root.join("engines");
    let ready = |folders| assets::missing(&engines, folders).is_empty();
    let (ocr, structure) = (
        !request.fast && ready(assets::ALL),
        !request.fast && ready(assets::STRUCTURE),
    );
    let complete = ocr && structure;
    if !(request.fast || complete) {
        eprintln!(
            "Note: {} not installed. `librarian engines install --structure` adds them.",
            match (ocr, structure) {
                (false, false) => "Local OCR and the structure models are",
                (false, true) => "Local OCR is",
                _ => "The structure models are",
            }
        );
    }
    let held;
    let layouts = match request.output {
        Some(folder) => {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("Cannot create {}", folder.display()))?;
            folder.join("layouts")
        }
        None => {
            held = tempfile::tempdir()?;
            held.path().join("layouts")
        }
    };
    let mut shape = request.shape.clone();
    let mut taught = Vec::new();
    if let (Some(folder), Some(shape)) = (request.learn, &mut shape) {
        let same = |a: &Path, b: &Path| a.canonicalize().ok() == b.canonicalize().ok();
        if request.output.is_some_and(|o| same(o, folder)) {
            bail!("The new results need another folder than the corrected ones");
        }
        let examples = corrected(folder)?;
        taught =
            pointing::teach(shape, &examples, &Weights::default()).map_err(anyhow::Error::msg)?;
        let mut all = Vec::new();
        pointing::learned(shape, "", &mut all);
        eprintln!(
            "Learned {} captions from {} corrected documents",
            all.len(),
            examples.len()
        );
        if let Some(output) = request.output {
            let mut out = csv::Writer::from_path(output.join("learned.csv"))?;
            out.write_record(["field", "caption", "trust"])?;
            for (field, learned) in all {
                let trust = format!("{:.2}", learned.trust);
                out.write_record([field, harmless(learned.caption.clone()), trust])?;
            }
            out.flush()?;
        }
    }
    let mut tables = Tables::default();
    let mut lines: Vec<u8> = Vec::new();
    let (mut done, mut failed, mut degraded) = (0, 0, 0);
    let start = Instant::now();
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let mut fill = |layout: &Path, name: String| -> Result<()> {
        let bytes =
            std::fs::read(layout).with_context(|| format!("Cannot read {}", layout.display()))?;
        let report = match &shape {
            Some(shape) => pointing::extract(
                &bytes,
                shape,
                &Weights::default(),
                request.certain,
                false,
                &taught,
            ),
            None => pointing::describe(&bytes),
        }
        .map_err(anyhow::Error::msg)?;
        let line = printed(&Line {
            document: &name,
            layout: request
                .output
                .and_then(|folder| layout.strip_prefix(folder).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/")),
            report: &report,
        })?;
        match request.output {
            Some(folder) => {
                // Two documents of one name keep their own files.
                let seen = names.entry(name.clone()).or_default();
                *seen += 1;
                let file = match *seen {
                    1 => format!("{name}.json"),
                    n => format!("{name}-{n}.json"),
                };
                let path = folder.join(file);
                std::fs::write(&path, &line)
                    .with_context(|| format!("Cannot write {}", path.display()))?;
                lines.extend(printed(&json!({"document": name, "data": report.data}))?);
                tables.add(&name, &report);
                let given = report.fields.iter().filter(|f| f.status == Status::Found);
                eprintln!("{name}: {} values found", given.count());
            }
            None => std::io::stdout().lock().write_all(&line)?,
        }
        Ok(())
    };
    for source in request.sources {
        if is_layout(source) {
            let name = source.file_name().unwrap_or_default().to_string_lossy();
            match fill(source, name.trim_end_matches(LAYOUT).to_owned()) {
                Ok(()) => done += 1,
                Err(error) => {
                    failed += 1;
                    eprintln!("Failed {}: {error:#}", source.display());
                }
            }
            continue;
        }
        let parsing = parse_cmd::Request {
            root: request.root,
            source,
            output: Some(&layouts),
            create_output: true,
            recursive: request.recursive,
            options: RenderOptions::default(),
            words: true,
            pdfium: None,
            ocr: ocr.then_some(request.language),
            selective: false,
            automatic: false,
            multilingual: false,
            server: None,
            careful: Careful::default(),
            structure: structure.then_some(parse::Scope::Every),
            attachments: false,
            redlines: false,
            json: false,
            jobs: request.jobs,
            patience: request.patience,
            // A document that changed since the last run is read again.
            replace: true,
            stop: Some(parse_cmd::interruptible()),
        };
        let outcome = parse_cmd::execute(&parsing, |_| {}, |_| {})?;
        for (path, error) in &outcome.failures {
            failed += 1;
            eprintln!("Failed {}: {error}", path.display());
        }
        failed += outcome.skipped;
        for file in &outcome.files {
            if let Some(warning) = file.warning() {
                eprintln!("{warning}");
            }
            degraded += usize::from(file.degraded.is_some());
            let Some(layout) = &file.json else { continue };
            let name = file.source.file_name().unwrap_or_default();
            match fill(layout, name.to_string_lossy().into_owned()) {
                Ok(()) => done += 1,
                Err(error) => {
                    failed += 1;
                    eprintln!("Failed {}: {error:#}", file.source.display());
                }
            }
        }
    }
    if let Some(folder) = request.output {
        std::fs::write(folder.join("records.jsonl"), lines)?;
        let written = tables.write(folder, shape.as_ref())?;
        eprintln!(
            "{done} documents in {:.1} s. Wrote records.jsonl, {} and one JSON file per document to {}",
            start.elapsed().as_secs_f64(),
            written.join(", "),
            folder.display()
        );
    }
    Ok(u8::from(failed + degraded > 0))
}

/// Rows for a spreadsheet: one table for the single values of the documents, one
/// for every list of records, and one with every value and its place.
#[derive(Default)]
struct Tables {
    kept: BTreeMap<String, Table>,
    places: Vec<[String; 15]>,
}

#[derive(Default)]
struct Table {
    /// In the order they were met.
    columns: Vec<String>,
    rows: Vec<Map<String, Value>>,
}

/// Which record is written: the list it stands in, its path in the data, and its
/// number within the document. All are empty for the document itself.
#[derive(Clone, Copy, Default)]
struct Place<'a> {
    list: &'a str,
    path: &'a str,
    number: &'a str,
}

/// One value as the text of a cell.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(list) => list.iter().map(plain).collect::<Vec<_>>().join("; "),
        other => other.to_string(),
    }
}

/// A spreadsheet would run text that begins like a formula. Numbers may begin
/// with a sign.
fn harmless(text: String) -> String {
    let risky = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let number = text
        .trim_start_matches(['+', '-', ' '])
        .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '$' | '€' | '£'))
        && !text.contains(|c: char| c.is_alphabetic() || c == '(');
    if risky && !number {
        format!("'{text}")
    } else {
        text
    }
}

impl Tables {
    fn add(&mut self, document: &str, report: &Report) {
        let mut said: BTreeMap<&str, &Found> = BTreeMap::new();
        for f in &report.fields {
            said.insert(&f.path, f);
            let area = f
                .bbox
                .map(|b| [b.x, b.y, b.w, b.h].map(|n| format!("{n:.1}")));
            let [x, y, w, h] = area.unwrap_or_default();
            let word = |v: Value| plain(&v);
            self.places.push([
                document.to_owned(),
                f.path.clone(),
                report.data.pointer(&f.path).map(plain).unwrap_or_default(),
                f.printed.clone().unwrap_or_default(),
                word(json!(f.status)),
                format!("{:.2}", f.confidence),
                f.page.map(|p| p.to_string()).unwrap_or_default(),
                x,
                y,
                w,
                h,
                f.caption.clone().unwrap_or_default(),
                word(json!(f.origin)),
                f.element.clone().unwrap_or_default(),
                f.cell.map(|[r, c]| format!("{r},{c}")).unwrap_or_default(),
            ]);
        }
        let root = match &report.data {
            Value::Array(list) => {
                self.list(document, "records", "", "", list, &said);
                return;
            }
            Value::Object(root) => root,
            _ => return,
        };
        let mut row = Map::from_iter([("document".to_owned(), json!(document))]);
        self.record(document, Place::default(), root, &mut row, &said);
        self.row("documents", row);
    }

    /// One row per record of a list. `at` numbers the record within its document.
    fn list(
        &mut self,
        document: &str,
        name: &str,
        path: &str,
        at: &str,
        list: &[Value],
        said: &BTreeMap<&str, &Found>,
    ) {
        // The names of the fixed tables are taken.
        let own = format!("{name}_list");
        let name = if matches!(name, "documents" | "values" | "learned") {
            &own
        } else {
            name
        };
        for (i, item) in list.iter().enumerate() {
            let Value::Object(fields) = item else {
                continue;
            };
            let number = if at.is_empty() {
                (i + 1).to_string()
            } else {
                format!("{at}.{}", i + 1)
            };
            let here = format!("{path}/{i}");
            let mut row = Map::from_iter([
                ("document".to_owned(), json!(document)),
                ("record".to_owned(), json!(number)),
            ]);
            let place = Place {
                list: name,
                path: &here,
                number: &number,
            };
            self.record(document, place, fields, &mut row, said);
            let own: Vec<&&Found> = said
                .range::<str, _>((Bound::Included(here.as_str()), Bound::Unbounded))
                .take_while(|(p, _)| p.starts_with(&here))
                .filter(|(p, f)| p[here.len()..].starts_with('/') && f.status == Status::Found)
                .map(|(_, f)| f)
                .collect();
            let sure = own.iter().map(|f| f.confidence).reduce(f32::min);
            row.insert("page".into(), json!(own.iter().find_map(|f| f.page)));
            row.insert(
                "lowest_confidence".into(),
                json!(sure.map(|c| format!("{c:.2}"))),
            );
            self.row(name, row);
        }
    }

    fn record(
        &mut self,
        document: &str,
        place: Place<'_>,
        fields: &Map<String, Value>,
        row: &mut Map<String, Value>,
        said: &BTreeMap<&str, &Found>,
    ) {
        let mut open: Vec<(String, String, &Map<String, Value>)> =
            vec![(String::new(), place.path.to_owned(), fields)];
        while let Some((lead, path, fields)) = open.pop() {
            for (key, value) in fields {
                let title = format!("{lead}{key}");
                let here = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
                match value {
                    Value::Object(inner) => open.push((format!("{title}."), here, inner)),
                    Value::Array(list) if list.iter().any(Value::is_object) => {
                        let list_name = if place.list.is_empty() {
                            title
                        } else {
                            format!("{}.{title}", place.list)
                        };
                        self.list(document, &list_name, &here, place.number, list, said);
                    }
                    other => {
                        row.insert(title, json!(plain(other)));
                    }
                }
            }
        }
    }

    fn row(&mut self, table: &str, row: Map<String, Value>) {
        let Table { columns, rows } = self.kept.entry(table.to_owned()).or_default();
        for key in row.keys() {
            if !columns.contains(key) {
                columns.push(key.clone());
            }
        }
        rows.push(row);
    }

    fn write(&self, folder: &Path, shape: Option<&Field>) -> Result<Vec<String>> {
        let mut order: Vec<String> = Vec::new();
        if let Some(shape) = shape {
            ordered(shape, "", &mut order);
        }
        let mut written = Vec::new();
        for (name, Table { columns, rows }) in &self.kept {
            let mut columns = columns.clone();
            let prefix = if name == "documents" || name == "records" {
                String::new()
            } else {
                format!("{name}.")
            };
            columns.sort_by_key(|c| match c.as_str() {
                "document" => 0,
                "record" => 1,
                "page" if name != "documents" => usize::MAX - 1,
                "lowest_confidence" => usize::MAX,
                c => {
                    let own = format!("{prefix}{c}");
                    2 + order.iter().position(|o| *o == own).unwrap_or(order.len())
                }
            });
            let file = format!(
                "{}.csv",
                name.replace(|c: char| !(c.is_alphanumeric() || "._-".contains(c)), "_")
            );
            let mut out = csv::Writer::from_path(folder.join(&file))?;
            out.write_record(columns.iter().map(|c| harmless(c.clone())))?;
            for row in rows {
                let cell = |c: &String| harmless(row.get(c).map(plain).unwrap_or_default());
                out.write_record(columns.iter().map(cell))?;
            }
            out.flush()?;
            written.push(file);
        }
        let mut out = csv::Writer::from_path(folder.join("values.csv"))?;
        out.write_record([
            "document",
            "path",
            "value",
            "printed",
            "status",
            "confidence",
            "page",
            "x",
            "y",
            "width",
            "height",
            "caption",
            "origin",
            "element",
            "cell",
        ])?;
        for place in &self.places {
            out.write_record(place.iter().map(|c| harmless(c.clone())))?;
        }
        out.flush()?;
        written.push("values.csv".into());
        Ok(written)
    }
}

/// The columns in the order of the schema.
fn ordered(field: &Field, lead: &str, out: &mut Vec<String>) {
    let inner = match &field.kind {
        Kind::Object(fields) => fields,
        Kind::List(item) => return ordered(item, lead, out),
        _ => return,
    };
    for f in inner {
        let title = format!("{lead}{}", f.name);
        out.push(title.clone());
        ordered(f, &format!("{title}."), out);
    }
}
