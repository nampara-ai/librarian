//! A published edition is addressed by the job and zero-based block in its search hit.
use crate::store::Library;
use anyhow::{Context, Result};
use librarian_core::{
    corpus::{Evidence, render_content},
    layout::{Cell, Rect, Role},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::BufReader,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct Passage {
    pub schema: &'static str,
    pub job: i64,
    pub block: u64,
    pub document: String,
    pub format: String,
    pub title: String,
    pub edition_path: String,
    pub original_path: PathBuf,
    pub original_blake3: String,
    pub markdown: String,
    pub sources: Vec<Source>,
    pub find: Option<String>,
    pub matching_cells: Vec<CellMatch>,
    pub matching_sources: Vec<usize>,
    pub edition_sources: Vec<usize>,
    pub image_path: Option<PathBuf>,
    pub source_warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Source {
    #[serde(flatten)]
    pub address: Evidence,
    /// The text in which the half-open UTF-8 offsets start and end were measured.
    pub byte_basis: &'static str,
    pub excerpt: Option<String>,
    pub cue: Option<Cue>,
    pub region_unit: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Cue {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Serialize)]
pub struct CellMatch {
    pub page: u32,
    pub element: String,
    pub row: u32,
    pub column: u32,
    pub rowspan: u32,
    pub colspan: u32,
    pub text: String,
    pub region: Rect,
    pub region_unit: &'static str,
    pub layout_asset: String,
}

struct ObservationText {
    ordinal: u64,
    original_offset: Option<u64>,
    method: String,
    text: String,
}

fn old_ordinal(name: &str) -> Option<u64> {
    if matches!(name, "parser" | "markdown" | "html-body") {
        return Some(0);
    }
    let (prefix, number) = name.split_once('-')?;
    match prefix {
        "window" | "records" | "html" | "docx" => number.parse().ok(),
        "cue" => number.trim_end_matches("-time").parse().ok(),
        "page" => number.parse::<u64>().ok()?.checked_sub(1),
        _ => None,
    }
}

fn source(mut address: Evidence, observed: Option<&ObservationText>, unit: &'static str) -> Source {
    let mut byte_basis = "unavailable";
    let mut cue = None;
    let mut excerpt = None;
    let range = address.start as usize..address.end as usize;
    if let Some(observed) = observed {
        address.ordinal = Some(observed.ordinal);
        if observed.method == "subtitle-cue" {
            // The extractor measures cue body offsets after joining cue lines with LF.
            let lines: Vec<_> = observed.text.lines().collect();
            if let Some((index, (start, end))) = lines
                .iter()
                .enumerate()
                .find_map(|(i, line)| line.split_once(" --> ").map(|timing| (i, timing)))
            {
                cue = Some(Cue {
                    start: start.trim().to_owned(),
                    end: end.split_whitespace().next().unwrap_or_default().to_owned(),
                });
                let text = if address.observation.ends_with("-time") {
                    byte_basis = "subtitle_label";
                    lines[..=index].join(" · ")
                } else {
                    byte_basis = "subtitle_body";
                    lines[index + 1..].join("\n")
                };
                excerpt = text.get(range).map(str::to_owned);
            } else {
                byte_basis = "observation_text";
                excerpt = observed.text.get(range).map(str::to_owned);
            }
        } else if address.observation.starts_with("ocr-") {
            byte_basis = "ocr_text";
        } else if !range.is_empty() {
            excerpt = observed.text.get(range).map(str::to_owned);
            if excerpt.is_some() {
                byte_basis = "observation_text";
                if let Some(base) = observed.original_offset {
                    address.original_bytes = Some([
                        base + u64::from(address.start),
                        base + u64::from(address.end),
                    ]);
                }
            }
        }
    }
    Source {
        region_unit: address.region.map(|_| unit),
        address,
        byte_basis,
        cue,
        excerpt,
    }
}

// Skip word geometry and the rest of the layout while reading cell data.
#[derive(Deserialize)]
struct SourceLayout {
    schema: String,
    document: TableDocument,
}

#[derive(Deserialize)]
struct TableDocument {
    elements: Vec<TableElement>,
}

#[derive(Deserialize)]
struct TableElement {
    id: String,
    page: u32,
    #[serde(default)]
    cells: Vec<Cell>,
}

/// Match the literal text at word boundaries. In particular, a search for 17
/// must not present a cell containing only 217 as the source of that number.
fn matches_literal(text: &str, needle: &str) -> bool {
    let text = text.to_lowercase();
    text.match_indices(needle).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + needle.len()..].chars().next();
        !(needle.starts_with(char::is_alphanumeric) && before.is_some_and(char::is_alphanumeric)
            || needle.ends_with(char::is_alphanumeric) && after.is_some_and(char::is_alphanumeric))
    })
}

fn cell_matches(
    root: &Path,
    sources: &[Source],
    needle: &str,
    unit: &'static str,
) -> (Vec<CellMatch>, Vec<String>) {
    let mut tables: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for s in sources {
        let e = &s.address;
        if let (Some(Role::Table), Some(asset), Some(id)) =
            (e.role, e.layout_asset.as_deref(), e.element.as_deref())
        {
            tables.entry(asset).or_default().insert(id);
        }
    }
    let mut matches = Vec::new();
    let mut warnings = Vec::new();
    let needle = needle.to_lowercase();
    for (asset, ids) in tables {
        let result = (|| -> Result<()> {
            let path = asset_path(root, asset)?;
            let layout: SourceLayout = serde_json::from_reader(BufReader::new(File::open(&path)?))?;
            anyhow::ensure!(
                layout.schema == "librarian-source-layout-v1",
                "Unsupported source layout {}",
                layout.schema
            );
            for element in layout
                .document
                .elements
                .into_iter()
                .filter(|e| ids.contains(e.id.as_str()))
            {
                for cell in element
                    .cells
                    .into_iter()
                    .filter(|c| matches_literal(&c.text, &needle))
                {
                    matches.push(CellMatch {
                        page: element.page,
                        element: element.id.clone(),
                        row: cell.row,
                        column: cell.col,
                        rowspan: cell.rowspan,
                        colspan: cell.colspan,
                        text: cell.text,
                        region: cell.bbox,
                        region_unit: unit,
                        layout_asset: asset.to_owned(),
                    });
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            warnings.push(format!("Cannot inspect cells in {asset}: {error:#}"));
        }
    }
    (matches, warnings)
}

fn asset_path(root: &Path, name: &str) -> Result<PathBuf> {
    let mut components = Path::new(name).components();
    anyhow::ensure!(
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none(),
        "Invalid workspace asset name"
    );
    Ok(root.join("assets").join(name))
}

impl Library {
    pub fn passage(&self, job: i64, block: u64, find: Option<&str>) -> Result<Passage> {
        let state = self.job(job)?;
        let input = self
            .retained_input(&state)?
            .context("Published job has no retained original")?;
        let edition_path: String = self
            .db
            .query_row(
                "SELECT path FROM publications WHERE job=? AND state='published'",
                [job],
                |r| r.get(0),
            )
            .optional()?
            .or(state.output)
            .with_context(|| format!("Job {job} has no published edition"))?;
        let title = crate::export::metadata(self, job)?.title;
        let segment = self
            .accepted(job, block)?
            .with_context(|| format!("No published passage for job {job}, block {block}"))?;
        let document = state.document.context("Published job has no document")?;
        let format = input.format;
        let unit = if format == "pdf" {
            "pdf_points"
        } else {
            "pixels"
        };
        let mut sources = Vec::new();
        let mut observed: Option<ObservationText> = None;
        let mut statement = self.db.prepare(
            "SELECT json_extract(payload,'$.method'),json_extract(payload,'$.raw_text')
             FROM observations WHERE document=? AND ordinal=?",
        )?;
        for address in segment.evidence {
            // The editorial handoff labels its output with a review-unit number
            // and the length of the polished prose. Those are edition coordinates.
            if address.observation.starts_with("editorial-") {
                continue;
            }
            let ordinal = address
                .ordinal
                .or_else(|| old_ordinal(&address.observation));
            if let Some(ordinal) = ordinal
                && observed.as_ref().is_none_or(|o| o.ordinal != ordinal)
            {
                observed = statement
                    .query_row(params![document, i64::try_from(ordinal)?], |r| {
                        Ok(ObservationText {
                            ordinal,
                            original_offset: None,
                            method: r.get(0)?,
                            text: r.get(1)?,
                        })
                    })
                    .optional()?;
            }
            // Older text jobs retained the windows but only recorded offsets
            // within each one. Reconstruct the file offset once per window.
            if address.original_bytes.is_none()
                && (address.observation.starts_with("window-") || address.observation == "markdown")
                && let Some(o) = observed.as_mut().filter(|o| Some(o.ordinal) == ordinal)
                && o.original_offset.is_none()
                && matches!(o.method.as_str(), "txt" | "text" | "log" | "markdown")
            {
                o.original_offset = Some(if o.ordinal == 0 {
                    0
                } else {
                    self.db.query_row("SELECT coalesce(sum(length(cast(json_extract(payload,'$.raw_text') as blob))),0) FROM observations WHERE document=? AND ordinal<?",
                        params![document, i64::try_from(o.ordinal)?], |r| r.get::<_, i64>(0))?.try_into()?
                });
            }
            sources.push(source(
                address,
                observed.as_ref().filter(|o| Some(o.ordinal) == ordinal),
                unit,
            ));
        }
        let find = find.map(str::trim).filter(|s| !s.is_empty());
        let (matching_cells, source_warnings) = find
            .map(|q| cell_matches(&self.root, &sources, q, unit))
            .unwrap_or_default();
        let markdown = render_content(&segment.content).map_err(anyhow::Error::msg)?;
        let mut matching_sources = Vec::new();
        let mut edition_sources = Vec::new();
        if let Some(find) = find {
            let needle = find.to_lowercase();
            for (index, s) in sources.iter().enumerate() {
                if s.excerpt
                    .as_ref()
                    .is_some_and(|text| matches_literal(text, &needle))
                {
                    matching_sources.push(index);
                }
                if s.address.edition_bytes.iter().any(|&[start, end]| {
                    usize::try_from(start)
                        .ok()
                        .zip(usize::try_from(end).ok())
                        .and_then(|(a, b)| markdown.get(a..b))
                        .is_some_and(|text| matches_literal(text, &needle))
                }) {
                    edition_sources.push(index);
                }
            }
        }
        Ok(Passage {
            schema: "librarian-passage-v1",
            job,
            block,
            document,
            format,
            title,
            original_path: self.root.join("originals").join(input.original),
            original_blake3: input.digest,
            edition_path,
            markdown,
            sources,
            find: find.map(str::to_owned),
            matching_cells,
            source_warnings,
            matching_sources,
            edition_sources,
            image_path: None,
        })
    }
}

#[derive(Clone, Copy)]
pub enum ImageTarget {
    Source(usize),
    Cell(usize),
}

impl Passage {
    pub fn source_has_image(&self, s: &Source) -> bool {
        s.address.asset.is_some()
            || (self.format == "pdf" && s.address.page > 0)
            || (s.region_unit == Some("pixels") && s.address.region.is_some())
    }
}

/// Render the recorded place directly from the retained file. PDF coordinates
/// are in the displayed page frame, including its rotation and crop box.
pub fn image_path(library: &Library, p: &Passage, target: ImageTarget) -> Result<PathBuf> {
    use pdfium_render::prelude::PdfRenderConfig;
    let (number, region, asset) = match target {
        ImageTarget::Source(index) => {
            let s = p
                .sources
                .get(index)
                .context("Source index is out of range")?;
            anyhow::ensure!(
                p.source_has_image(s),
                "This source has no recorded image or page location"
            );
            (s.address.page, s.address.region, s.address.asset.as_deref())
        }
        ImageTarget::Cell(index) => {
            let c = p
                .matching_cells
                .get(index)
                .context("Matching cell index is out of range")?;
            (c.page, Some(c.region), None)
        }
    };
    let original = library.original_path(p.job)?;
    let (image, width, height) = if p.format == "pdf" && number > 0 {
        let engine = crate::parse::pdfium(&library.root, None)?;
        let pdf = engine.load_pdf_from_file(&original, None)?;
        let page = pdf.pages().get(i32::try_from(number - 1)?)?;
        let width = page.width().value;
        let height = page.height().value;
        let image = page
            .render_with_config(
                &PdfRenderConfig::new()
                    .set_target_width(((width / 72. * 200.) as i32).clamp(900, 2600))
                    .set_maximum_height(4200),
            )?
            .as_image()?;
        (image, width, height)
    } else if region.is_some()
        && matches!(p.format.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp")
    {
        let image = crate::extract::displayed_image(&original)?;
        let (width, height) = (image.width() as f32, image.height() as f32);
        (image, width, height)
    } else if let Some(asset) = asset {
        return asset_path(&library.root, asset);
    } else {
        anyhow::bail!("No source image can be read for this location");
    };
    let image = if let Some(r) = region {
        anyhow::ensure!(
            r.finite() && r.w > 0. && r.h > 0. && width > 0. && height > 0.,
            "Invalid recorded source rectangle"
        );
        let sx = image.width() as f32 / width;
        let sy = image.height() as f32 / height;
        let x = (r.x * sx).floor() as u32;
        let y = (r.y * sy).floor() as u32;
        let right = ((r.right() * sx).ceil() as u32).min(image.width());
        let bottom = ((r.bottom() * sy).ceil() as u32).min(image.height());
        anyhow::ensure!(
            x < right && y < bottom,
            "Recorded source rectangle is outside the page"
        );
        image.crop_imm(x, y, right - x, bottom - y)
    } else {
        image
    };
    asset_path(&library.root, &crate::extract::save_image(library, &image)?)
}
