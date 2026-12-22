//! A published edition is addressed by the job and zero-based block in its search hit.
use crate::store::Library;
use anyhow::{Context, Result};
use librarian_core::{
    corpus::{Evidence, render_tracked},
    layout::Rect,
};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::path::{Component, Path, PathBuf};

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
    pub revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_resolution: Option<Resolution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_cell: Option<DisplayCell>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formatted_match: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined_table: bool,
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
    pub region: Option<Rect>,
    pub region_unit: Option<&'static str>,
    pub layout_asset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplayCell>,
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
        formatted_match: None,
        joined_table: false,
    }
}

mod cells;
mod literal;
pub(crate) use cells::Tables;
pub use cells::{DisplayCell, Resolution};

pub fn footnote_locations(text: &str, label: &str) -> (bool, usize) {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    let mut referenced = false;
    let mut definitions = 0;
    for event in Parser::new_ext(
        text,
        librarian_core::markdown_options() | Options::ENABLE_OLD_FOOTNOTES,
    ) {
        match event {
            Event::FootnoteReference(id) if id.as_ref() == label => referenced = true,
            Event::Start(Tag::FootnoteDefinition(id)) if id.as_ref() == label => definitions += 1,
            _ => {}
        }
    }
    (referenced, definitions)
}
pub(crate) use literal::index_terms;
use literal::{folded, matches_literal};

pub fn revision(job: i64, block: u64, segment: &librarian_core::corpus::Segment) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    serde_json::to_writer(&mut hash, &(job, block, segment))?;
    Ok(hash.finalize().to_hex().to_string())
}

pub(crate) fn asset_path(library: &Library, name: &str) -> Result<PathBuf> {
    let mut components = Path::new(name).components();
    anyhow::ensure!(
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none(),
        "Invalid workspace asset name"
    );
    let assets = library.root.join("assets");
    let path = assets.join(name);
    let info = path.symlink_metadata()?;
    anyhow::ensure!(
        info.is_file() && (!library.gui() || assets.canonicalize()? == assets),
        "Expected a regular image or layout in workspace assets"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        anyhow::ensure!(info.nlink() == 1, "Unexpected link to a workspace asset");
    }
    Ok(path)
}

pub(crate) fn verified_asset(library: &Library, name: &str) -> Result<PathBuf> {
    let path = asset_path(library, name)?;
    let digest = name.split(['.', '-']).next().unwrap_or_default();
    anyhow::ensure!(
        digest.len() == 64 && crate::export::file_digest(&path)? == digest,
        "The retained image has changed"
    );
    Ok(path)
}

impl Library {
    pub fn passage(&self, job: i64, block: u64, find: Option<&str>) -> Result<Passage> {
        self.passage_at(job, block, find, None)
    }

    pub fn passage_at(
        &self,
        job: i64,
        block: u64,
        find: Option<&str>,
        slot: Option<DisplayCell>,
    ) -> Result<Passage> {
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
        let revision = revision(job, block, &segment)?;
        let document = state.document.context("Published job has no document")?;
        let format = input.format;
        let unit = if format == "pdf" {
            "pdf_points"
        } else {
            "pixels"
        };
        let mut sources: Vec<Source> = Vec::new();
        let mut tables = std::collections::BTreeMap::new();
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
            let joined = if address.role == Some(librarian_core::layout::Role::Table) {
                let key = (
                    address.layout_asset.clone(),
                    address.observation.clone(),
                    address.start,
                    address.end,
                );
                let first = *tables.entry(key).or_insert(sources.len());
                if first < sources.len() {
                    sources[first].joined_table = true;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            let mut item = source(
                address,
                observed
                    .as_ref()
                    .filter(|o| Some(o.ordinal) == ordinal && !joined),
                unit,
            );
            item.joined_table = joined;
            sources.push(item);
        }
        let mut image_warnings = Vec::new();
        if let librarian_core::corpus::Content::Figure { asset, .. } = &segment.content
            && let Some(name) = asset.strip_prefix("assets/")
            && let [s] = sources.as_mut_slice()
            && s.address.asset.is_none()
            && s.address.layout_asset.is_none()
            && let Some(row) = s.address.ordinal
        {
            let copies:i64=self.db.query_row("SELECT count(*) FROM observations o,json_each(o.payload,'$.visuals') v WHERE o.document=? AND o.ordinal=? AND json_extract(v.value,'$.asset')=?",
                params![document,i64::try_from(row)?,name],|r|r.get(0))?;
            if copies > 0 {
                s.address.asset = Some(name.to_owned());
                if copies > 1 {
                    image_warnings.push("This older edition reused the same image. The bytes agree but the original panel position is uncertain.".to_string());
                }
            }
        }
        let find = find.map(str::trim).filter(|s| !s.is_empty());
        let mut table_line = None;
        let markdown =
            render_tracked(&segment.content, &mut table_line).map_err(anyhow::Error::msg)?;
        let (matching_cells, cell_resolution, mut source_warnings) =
            if slot.is_some() || find.is_some() || sources.iter().any(|s| s.joined_table) {
                cells::Query {
                    document: &document,
                    markdown: &markdown,
                    sources: &mut sources,
                    unit,
                    needle: find,
                    slot,
                }
                .resolve(self, &segment.content, &segment.id, table_line)
            } else {
                Default::default()
            };
        source_warnings.extend(image_warnings);
        let mut matching_sources = Vec::new();
        let mut edition_sources = Vec::new();
        if let Some(find) = find {
            let needle = folded(find);
            for (index, s) in sources.iter_mut().enumerate() {
                if s.excerpt
                    .as_ref()
                    .is_some_and(|text| matches_literal(text, &needle))
                {
                    matching_sources.push(index);
                } else if (matches!(format.as_str(), "md" | "markdown")
                    || s.address.layout_asset.is_some())
                    && !s.joined_table
                    && let Some(raw) = s.excerpt.as_ref()
                {
                    s.formatted_match = literal::reading_match(raw, &needle);
                }
                if !s.joined_table
                    && s.address.edition_bytes.iter().any(|&[start, end]| {
                        usize::try_from(start)
                            .ok()
                            .zip(usize::try_from(end).ok())
                            .and_then(|(a, b)| markdown.get(a..b))
                            .is_some_and(|text| matches_literal(text, &needle))
                    })
                {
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
            revision,
            cell_resolution,
            display_cell: slot,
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
    pub fn cell_has_image(&self, c: &CellMatch) -> bool {
        c.region.is_some_and(|r| r.w > 0. && r.h > 0.)
            && ((self.format == "pdf" && c.page > 0)
                || matches!(
                    self.format.as_str(),
                    "jpg" | "jpeg" | "png" | "bmp" | "webp"
                ))
    }

    pub fn source_has_image(&self, s: &Source) -> bool {
        s.address.asset.is_some()
            || (self.format == "pdf" && s.address.page > 0)
            || (s.region_unit == Some("pixels") && s.address.region.is_some())
    }
}

/// Render the recorded place directly from the retained file. PDF coordinates
/// are in the displayed page frame, including its rotation and crop box.
pub fn image_path(library: &Library, p: &Passage, target: ImageTarget) -> Result<PathBuf> {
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
            anyhow::ensure!(
                p.cell_has_image(c),
                "No image region was recorded for this cell. Inspect the table source instead."
            );
            (c.page, c.region, None)
        }
    };
    if let Some(name) = asset
        && region.is_none()
    {
        return verified_asset(library, name);
    }
    let original = library.original_path(p.job)?;
    let (image, width, height) = if p.format == "pdf" && number > 0 {
        let engine = crate::parse::pdfium(library.engine_root(), None)?;
        let pdf = engine.load_pdf_from_file(&original, None)?;
        let page = pdf.pages().get(i32::try_from(number - 1)?)?;
        let width = page.width().value;
        let height = page.height().value;
        let image = crate::parse::render_page(&page, width)?;
        (image, width, height)
    } else if region.is_some()
        && matches!(p.format.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp")
    {
        let image = crate::extract::displayed_image(&original)?;
        let (width, height) = (image.width() as f32, image.height() as f32);
        (image, width, height)
    } else if let Some(asset) = asset {
        return verified_asset(library, asset);
    } else {
        anyhow::bail!("No source image can be read for this location");
    };
    let image = if let Some(r) = region {
        crate::parse::crop_region(&image, width, height, r)
            .context("Recorded source rectangle is outside the page")?
    } else {
        image
    };
    asset_path(library, &crate::extract::save_image(library, &image)?)
}
