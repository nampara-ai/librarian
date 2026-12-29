use crate::{config::Config, store::Library};
use anyhow::{Context, Result, bail};
use librarian_core::corpus::{Cell, Content, Evidence, Segment, split_text};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufReader, Read, Write},
    path::Path,
};

mod docx;
mod html;
mod pdf;
mod structured;

// Stored verbatim in existing workspaces. Keep these stable for review indexing.
pub(crate) mod notices {
    pub const UNREAD: &str = "Image region awaits local OCR";
    pub const RULED_TABLE: &str =
        "Verify the ruled table and its values against the retained source image";
    pub const NO_TEXT: &str = "Local OCR found no text in this image; inspect the retained source";
    pub const NATIVE_OVERLAP: &str =
        "OCR matched existing words; verify remaining content against the retained source image";
    pub const LOCAL_OCR: &str = "Verify the local OCR reading against the retained source image";
    pub const UNCERTAIN_TABLE: &str =
        "Verify the uncertain table rows and cells against the original page";
    pub const EMBEDDED_OCR: &str = "Verify the embedded OCR reading against the original page";
}

pub const EXTRACT_VERSION: &str = "extract-v2";
pub const WINDOW_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Visual {
    pub asset: String,
    pub purpose: String,
    pub replace_page: bool,
    pub after_block: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub page: u32,
    pub method: String,
    pub raw_text: String,
    pub blocks: Vec<Segment>,
    pub visuals: Vec<Visual>,
    pub findings: Vec<String>,
}

fn check_table_size(format: &str, rows: u32, columns: u32) -> Result<()> {
    if u64::from(rows) * u64::from(columns) > 1_000_000 {
        bail!("{format} table exceeds the limit of 1,000,000 cell positions");
    }
    Ok(())
}

pub fn format(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn snapshot(
    library: &Library,
    job: i64,
    path: &Path,
    config: &Config,
) -> Result<(String, String, String)> {
    let reviewed = crate::pipeline::selected::Source::load(library, job)?;
    let mut input = match &reviewed {
        Some(source) => source.open(path)?,
        None => File::open(path).with_context(|| format!("Cannot read {}", path.display()))?,
    };
    if !input.metadata()?.is_file() {
        bail!("Source is not a regular file");
    }
    if input.metadata()?.len() > config.processing.max_file_bytes {
        bail!("Input exceeds configured file-size limit");
    }
    let mut temp = tempfile::NamedTempFile::new_in(library.root.join("originals"))?;
    let mut hash = blake3::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        if !library.active(job)? {
            bail!("Job paused or cancelled");
        }
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > config.processing.max_file_bytes {
            bail!("Input exceeds configured file-size limit");
        }
        hash.update(&buffer[..n]);
        temp.write_all(&buffer[..n])?;
    }
    if total == 0 {
        bail!("Input is empty");
    }
    let digest = hash.finalize().to_hex().to_string();
    if let Some(source) = &reviewed {
        source.verify_file(path, &input)?;
        source.check_digest(&digest, config)?;
    }
    let extension = format(path);
    let extension = if extension.len() <= 16 && extension.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        extension
    } else {
        "bin".into()
    };
    let name = retain_blob(temp, &library.root.join("originals"), &digest, &extension)?;
    Ok((digest, name, extension))
}

/// An interrupted copy on a volume without exclusive rename may leave an
/// incomplete candidate. Keep it intact and retain the source under the first
/// free name. Only a verified regular file may become the retained original.
fn retain_blob(
    mut staged: tempfile::NamedTempFile,
    folder: &Path,
    digest: &str,
    extension: &str,
) -> Result<String> {
    for number in 0..100_000 {
        let name = if number == 0 {
            format!("{digest}.{extension}")
        } else {
            format!("{digest}-{number}.{extension}")
        };
        let path = folder.join(&name);
        match path.symlink_metadata() {
            Ok(metadata) => {
                if metadata.is_file() && crate::export::file_digest(&path)? == digest {
                    return Ok(name);
                }
                continue;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        match crate::try_persist_new(staged, &path) {
            Ok(()) => {
                #[cfg(unix)]
                File::open(folder)?.sync_all()?;
                return Ok(name);
            }
            Err(failure) if failure.error.kind() == std::io::ErrorKind::AlreadyExists => {
                staged = failure.file;
                if path.symlink_metadata()?.is_file()
                    && crate::export::file_digest(&path)? == digest
                {
                    return Ok(name);
                }
            }
            Err(failure) => return Err(failure.error.into()),
        }
    }
    bail!("Could not allocate a retained file for {digest}")
}

pub fn save_asset(library: &Library, bytes: &[u8], extension: &str) -> Result<String> {
    let folder = library.root.join("assets");
    let digest = blake3::hash(bytes).to_hex().to_string();
    let mut temp = tempfile::NamedTempFile::new_in(&folder)?;
    temp.write_all(bytes)?;
    retain_blob(temp, &folder, &digest, extension)
}

pub fn save_image(library: &Library, image: &image::DynamicImage) -> Result<String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png)?;
    save_asset(library, bytes.get_ref(), "png")
}

pub fn segment(id: &str, page: u32, start: usize, end: usize, content: Content) -> Segment {
    Segment {
        id: format!("{id}:{start}-{end}"),
        content,
        evidence: vec![Evidence {
            observation: id.into(),
            page,
            start: start as u32,
            end: end as u32,
            ..Evidence::default()
        }],
        findings: vec![],
        continuation: false,
        tight_join: false,
        logical_part: None,
    }
}

pub fn plain_blocks(text: &str, id: &str, page: u32, limit: usize) -> Vec<Segment> {
    let mut blocks = Vec::new();
    let mut offset = 0;
    let mut start = None;
    let mut emit = |start: usize, end: usize| {
        for (index, (a, b)) in split_text(&text[start..end], limit).into_iter().enumerate() {
            let mut block = segment(
                id,
                page,
                start + a,
                start + b,
                Content::Prose {
                    text: text[start + a..start + b]
                        .trim()
                        .replace("\r\n", "\n")
                        .replace('\n', " "),
                },
            );
            block.continuation = index > 0;
            block.tight_join = index > 0
                && text[start + a..]
                    .chars()
                    .next()
                    .is_some_and(|c| !c.is_whitespace())
                && text[..start + a]
                    .chars()
                    .next_back()
                    .is_some_and(|c| !c.is_whitespace());
            blocks.push(block);
        }
    };
    for line in text.split_inclusive('\n') {
        if line.trim().is_empty() {
            if let Some(s) = start.take() {
                emit(s, offset);
            }
        } else if start.is_none() {
            start = Some(offset);
        }
        offset += line.len();
    }
    if let Some(s) = start {
        emit(s, text.len());
    }
    blocks
}

pub fn markdown_blocks(text: &str, id: &str, page: u32) -> Vec<Segment> {
    use pulldown_cmark::{Event, Parser, Tag};
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut editable = false;
    let mut cursor = 0;
    for (event, range) in
        Parser::new_ext(text, librarian_core::markdown_options()).into_offset_iter()
    {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    start = range.start;
                    editable = matches!(
                        tag,
                        Tag::Paragraph | Tag::Heading { .. } | Tag::List(_) | Tag::BlockQuote(_)
                    );
                }
                depth += 1;
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let end = range.end;
                    if start > cursor && !text[cursor..start].trim().is_empty() {
                        blocks.push(segment(
                            id,
                            page,
                            cursor,
                            start,
                            Content::Markdown {
                                text: text[cursor..start].into(),
                            },
                        ));
                    }
                    let raw = text[start..end].to_owned();
                    let content = if editable {
                        Content::MarkdownProse { text: raw }
                    } else {
                        Content::Markdown { text: raw }
                    };
                    blocks.push(segment(id, page, start, end, content));
                    cursor = end;
                }
            }
            _ => {}
        }
    }
    if cursor < text.len() && !text[cursor..].trim().is_empty() {
        blocks.push(segment(
            id,
            page,
            cursor,
            text.len(),
            Content::Markdown {
                text: text[cursor..].into(),
            },
        ));
    }
    blocks
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct OriginalGrid {
    pub first_record: Option<u64>,
    pub padding: Vec<u32>,
}

#[derive(Serialize)]
struct Retained<'a> {
    #[serde(flatten)]
    observation: &'a Observation,
    #[serde(skip_serializing_if = "Option::is_none")]
    grid: Option<OriginalGrid>,
}

pub fn persist(
    library: &Library,
    job: i64,
    document: &str,
    ordinal: u64,
    observation: &Observation,
) -> Result<()> {
    persist_with_grid(library, job, document, ordinal, observation, None)
}

fn persist_with_grid(
    library: &Library,
    job: i64,
    document: &str,
    ordinal: u64,
    observation: &Observation,
    grid: Option<OriginalGrid>,
) -> Result<()> {
    crate::editorial::pages::checkpoint(library, job)?;
    if !library.active(job)? {
        bail!("Job paused or cancelled");
    }
    library.db.execute(
        "INSERT OR IGNORE INTO observations(document,ordinal,payload) VALUES(?,?,?)",
        params![
            document,
            ordinal as i64,
            serde_json::to_string(&Retained { observation, grid })?
        ],
    )?;
    library.progress(job, "extracting", ordinal + 1, 0)?;
    crate::editorial::pages::record(library, job, ordinal, observation)?;
    Ok(())
}

pub fn observed(library: &Library, document: &str, ordinal: u64) -> Result<bool> {
    Ok(library
        .db
        .query_row(
            "SELECT 1 FROM observations WHERE document=? AND ordinal=?",
            params![document, ordinal as i64],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub(crate) const SCANNED_PAGE: &str = "scanned page for visual review";

/// These formats share the position-aware local reader.
pub(crate) fn uses_layout(config: &Config, extension: &str) -> bool {
    config.processing.pipeline == "fast"
        && matches!(extension, "pdf" | "jpg" | "jpeg" | "png" | "bmp" | "webp")
}

fn parsed_pdf(
    library: &Library,
    job: i64,
    document: &str,
    path: &Path,
    mut reader: Option<&mut crate::parse::Reader>,
) -> Result<()> {
    let engine = crate::parse::pdfium(library.engine_root(), None)?;
    let mut last_report = None;
    let parsed = crate::parse::parse_retaining(
        &engine,
        path,
        crate::parse::Engines {
            reader: reader.as_deref_mut(),
            modelled: None,
            drawing: None,
            ..Default::default()
        },
        Some(&mut |crop| save_image(library, crop)),
        |done, total| {
            crate::editorial::pages::checkpoint(library, job)?;
            // Keep the watch screen current without a disk write per page on text PDFs.
            if last_report.is_none_or(|at: std::time::Instant| at.elapsed().as_secs() >= 1)
                || done + 1 == total
            {
                library.progress(job, "extracting", done as u64, total as u64)?;
                last_report = Some(std::time::Instant::now());
            }
            Ok(())
        },
    )?;
    if !parsed.ocr_pages.is_empty() {
        library.event(
            job,
            "info",
            &format!(
                "Read {} page(s) with image regions using {}",
                parsed.ocr_pages.len(),
                reader.as_ref().map_or("OCR", |r| r.name())
            ),
        )?;
    }
    persist_layout(library, job, document, &parsed.input, &parsed.document)
}

fn persist_layout(
    library: &Library,
    job: i64,
    document: &str,
    input: &librarian_core::layout::DocumentInput,
    parsed: &librarian_core::layout::Document,
) -> Result<()> {
    use librarian_core::layout::{self, Origin, RasterStatus, Role, Tier};
    #[derive(Serialize)]
    struct SourceLayout<'a> {
        schema: &'static str,
        document: &'a layout::Document,
        source_document: &'a str,
        tables: &'a [layout::TableProjection],
        pages: &'a [layout::PageInput],
        fonts: &'a [layout::Font],
        outline: &'a [layout::OutlineItem],
    }
    let mut spans = Vec::new();
    let options = layout::RenderOptions {
        reading_edition: input.format == "pdf",
        ..Default::default()
    };
    let mut tables = Vec::new();
    let text = layout::markdown_with_locations(
        parsed,
        options,
        |range, e| spans.push((range, e.order)),
        Some(&mut tables),
    );
    let map = save_asset(
        library,
        &serde_json::to_vec(&SourceLayout {
            schema: "librarian-source-layout-v1",
            document: parsed,
            source_document: document,
            tables: &tables,
            pages: &input.pages,
            fonts: &input.fonts,
            outline: &input.outline,
        })?,
        "json",
    )?;
    let mut blocks = markdown_blocks(&text, "parser", 0);
    let mut cursor = 0;
    for block in &mut blocks {
        let range = block.evidence[0].clone();
        while cursor < spans.len() && spans[cursor].0.end <= range.start as usize {
            cursor += 1;
        }
        for (span, order) in spans[cursor..]
            .iter()
            .take_while(|(s, _)| s.start < range.end as usize)
        {
            let e = parsed
                .source_element(*order)
                .context("Reading source element is missing")?;
            let page = &input.pages[e.page as usize - 1];
            let region = page
                .raster_regions
                .iter()
                .filter(|r| r.bbox.intersection_area(&e.bbox) > 0.)
                .max_by(|a, b| {
                    a.bbox
                        .intersection_area(&e.bbox)
                        .total_cmp(&b.bbox.intersection_area(&e.bbox))
                });
            let mut evidence = range.clone();
            evidence.page = e.page;
            evidence.start = evidence.start.max(span.start as u32);
            evidence.end = evidence.end.min(span.end as u32);
            evidence.region = Some(e.bbox);
            evidence.element = Some(e.id.clone());
            evidence.role = Some(e.role);
            evidence.origin = Some(e.origin);
            evidence.confidence = Some(e.confidence);
            evidence.asset = e
                .image_asset
                .clone()
                .or_else(|| region.and_then(|r| r.asset.clone()));
            // Images belong to the retained source. Keep the actual picture
            // outside the copyeditor's mutable prose, even with OCR labels nearby.
            if let Some(asset) = &e.image_asset
                && range.start as usize == span.start
            {
                let alt = format!("Illustration on page {}", e.page);
                if matches!(&block.content, Content::MarkdownProse { text } if text.trim() == format!("![{alt}](assets/{asset})"))
                {
                    block.content = Content::Figure {
                        asset: format!("assets/{asset}"),
                        alt,
                        caption: String::new(),
                        description: String::new(),
                    };
                }
            }
            evidence.layout_asset = Some(map.clone());
            block.evidence.push(evidence);
            let finding = if e.order as usize >= parsed.elements.len() {
                // The reading figure carries the printed pixels and selectable
                // native callouts. Its source OCR table is retained separately.
                None
            } else if let Some(r) =
                region.filter(|_| e.role == Role::Picture || e.origin == Origin::Ocr)
            {
                match (r.status, r.ruled, e.role) {
                    (RasterStatus::Unread, _, _) => Some(notices::UNREAD),
                    (_, true, Role::Picture | Role::Table) => Some(notices::RULED_TABLE),
                    (RasterStatus::NoText, _, _) => Some(notices::NO_TEXT),
                    (RasterStatus::NativeCovered, _, _) => Some(notices::NATIVE_OVERLAP),
                    (RasterStatus::Recognized, _, _) => Some(notices::LOCAL_OCR),
                }
            } else if e.role == Role::Table && e.confidence < 0.6 {
                Some(notices::UNCERTAIN_TABLE)
            } else if e.origin == Origin::OcrLayer {
                Some(notices::EMBEDDED_OCR)
            } else {
                None
            };
            if let Some(finding) = finding {
                let message = format!("Page {}: {finding}", e.page);
                if !block.findings.contains(&message) {
                    block.findings.push(message);
                }
            }
        }
        if block.evidence.len() > 1 {
            block.evidence.remove(0);
        }
    }
    if blocks.is_empty() {
        bail!("No content could be read from this document; the original is retained");
    }
    // A skipped widget or a covered word can occur on an otherwise clean page.
    // Keep the notice with its first block, independently of routine OCR reminders.
    // If no block owns the page, retain its page number on the first block.
    let mut locations = BTreeMap::new();
    for (index, block) in blocks.iter().enumerate() {
        for evidence in &block.evidence {
            let (_, flagged) = locations.entry(evidence.page).or_insert((index, false));
            *flagged |= !block.findings.is_empty();
        }
    }
    for route in &parsed.routing {
        let page = input
            .pages
            .get(route.page.saturating_sub(1) as usize)
            .filter(|p| p.number == route.page);
        let (first, flagged) = locations.get(&route.page).copied().unwrap_or_default();
        let unread = route.tier == Tier::Ocr || page.is_some_and(|p| p.unopened);
        if unread && !flagged {
            // This already includes the widget notice, if any.
            blocks[0]
                .findings
                .push(format!("Page {}: {}", route.page, route.reasons.join(", ")));
        } else if let Some(page) = page {
            let notices = page.widget_notice().into_iter().chain(page.cover_notices());
            blocks[first]
                .findings
                .extend(notices.map(|notice| format!("Page {}: {notice}", route.page)));
        }
    }
    let raster_page = (input.format != "pdf").then(|| &input.pages[0]);
    let visuals = raster_page
        .filter(|page| page.words.is_empty() || page.words.iter().any(|w| w.confidence < 0.8))
        .and_then(|page| page.raster_regions.first()?.asset.clone())
        .map(|asset| Visual {
            asset,
            purpose: SCANNED_PAGE.into(),
            replace_page: true,
            after_block: 0,
        })
        .into_iter()
        .collect();
    persist(
        library,
        job,
        document,
        0,
        &Observation {
            page: raster_page.map_or(0, |p| p.number),
            method: "parser".into(),
            raw_text: text,
            blocks,
            visuals,
            findings: vec![],
        },
    )
}

pub(crate) fn displayed_image(path: &Path) -> Result<image::DynamicImage> {
    use image::ImageDecoder;
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_000);
    limits.max_image_height = Some(16_000);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation()?;
    let mut image = image::DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

pub fn extract_file(
    library: &Library,
    job: i64,
    document: &str,
    path: &Path,
    extension: &str,
    config: &Config,
    local_reader: Option<&mut crate::parse::Reader>,
) -> Result<()> {
    if config.processing.pipeline == "editorial"
        && matches!(
            extension,
            "docx" | "pptx" | "ppt" | "doc" | "odt" | "odp" | "rtf" | "xlsx" | "ods"
        )
    {
        anyhow::ensure!(
            !library.restricted(),
            "Office page rendering requires the launch or active profile"
        );
        let pdf = crate::editorial::pages::office_pdf(library, job, path, config)?;
        return pdf::extract(library, job, document, &pdf, config);
    }
    if config.processing.pipeline == "fast" && extension == "pdf" {
        return parsed_pdf(library, job, document, path, local_reader);
    }
    match extension {
        "txt" | "text" | "log" => text_file(library, job, document, path, extension, config),
        "csv" | "tsv" => structured::delimited(
            library,
            job,
            document,
            path,
            if extension == "csv" { b',' } else { b'\t' },
        ),
        "srt" | "vtt" => structured::subtitles(library, job, document, path, config),
        "tif" | "tiff" => structured::tiff(library, job, document, path),
        "gif" => structured::gif(library, job, document, path),
        "md" | "markdown" => {
            let text = bounded_read(path, 64 * 1024 * 1024)?;
            let mut blocks = markdown_blocks(&text, "markdown", 0);
            if text.contains('!')
                && let Some(first) = blocks.first_mut()
            {
                let count = crate::export::edition::markdown_assets(&text).len();
                if count != 0 {
                    let links = if count == 1 {
                        "local image link"
                    } else {
                        "local image links"
                    };
                    first.findings.push(format!("Check {count} {links} in the source Markdown. Import kept the links without copying the linked files."));
                }
            }
            persist(
                library,
                job,
                document,
                0,
                &Observation {
                    page: 0,
                    method: "markdown".into(),
                    raw_text: text,
                    blocks,
                    visuals: vec![],
                    findings: vec![],
                },
            )
        }
        "docx" => docx::extract(library, job, document, path, config),
        "html" | "htm" | "xhtml" => html::extract(library, job, document, path, config),
        "pdf" => pdf::extract(library, job, document, path, config),
        "png" | "jpg" | "jpeg" | "bmp" | "webp" => {
            let image = displayed_image(path)?;
            let asset = save_asset(library, &std::fs::read(path)?, extension)?;
            if uses_layout(config, extension) {
                let (input, layout) =
                    crate::parse::raster_document(&image, extension, &asset, local_reader)?;
                return persist_layout(library, job, document, &input, &layout);
            }
            persist(
                library,
                job,
                document,
                0,
                &Observation {
                    page: 1,
                    method: "image".into(),
                    raw_text: String::new(),
                    blocks: vec![],
                    visuals: vec![Visual {
                        asset,
                        purpose: "page".into(),
                        replace_page: true,
                        after_block: 0,
                    }],
                    findings: vec![],
                },
            )
        }
        _ => bail!(
            "Unsupported format .{extension}; source retained. Supported: text, Markdown, SRT/VTT, CSV/TSV, HTML, DOCX, PDF and common raster images"
        ),
    }
}

fn text_file(
    library: &Library,
    job: i64,
    document: &str,
    path: &Path,
    extension: &str,
    config: &Config,
) -> Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut carry = Vec::new();
    let mut ordinal = 0;
    let mut continuing = false;
    let mut tight_join = false;
    loop {
        let mut bytes = vec![0u8; WINDOW_BYTES];
        let n = reader.read(&mut bytes)?;
        bytes.truncate(n);
        carry.extend(bytes);
        if carry.is_empty() {
            break;
        }
        let valid = match std::str::from_utf8(&carry) {
            Ok(_) => carry.len(),
            Err(e) if e.error_len().is_none() && n > 0 => e.valid_up_to(),
            Err(_) => bail!("Text input is not valid UTF-8; convert its encoding before import"),
        };
        let mut end = valid;
        if n > 0
            && let Some(pos) = carry[..valid].windows(2).rposition(|w| w == b"\n\n")
            && pos > valid / 2
        {
            end = pos + 2;
        }
        let text = String::from_utf8(carry[..end].to_vec())?;
        carry.drain(..end);
        if !observed(library, document, ordinal)? {
            let id = format!("window-{ordinal}");
            let mut blocks = if matches!(extension, "md" | "markdown") {
                markdown_blocks(&text, &id, 0)
            } else {
                plain_blocks(&text, &id, 0, config.processing.chunk_bytes)
            };
            if continuing && !blocks.is_empty() && matches!(extension, "txt" | "text" | "log") {
                blocks[0].continuation = true;
                blocks[0].tight_join =
                    tight_join && text.chars().next().is_some_and(|c| !c.is_whitespace());
            }
            let findings = if matches!(extension, "md" | "markdown") && n > 0 && end == valid {
                vec!["Markdown window ended without a paragraph boundary; inspect structure at this source boundary".into()]
            } else {
                vec![]
            };
            persist(
                library,
                job,
                document,
                ordinal,
                &Observation {
                    page: 0,
                    method: extension.into(),
                    raw_text: text.clone(),
                    blocks,
                    visuals: vec![],
                    findings,
                },
            )?;
        }
        continuing = !text.ends_with("\n\n");
        tight_join = text.chars().next_back().is_some_and(|c| !c.is_whitespace());
        ordinal += 1;
        if n == 0 && carry.is_empty() {
            break;
        }
    }
    Ok(())
}

pub(super) fn bounded_read(path: &Path, limit: u64) -> Result<String> {
    let file = File::open(path)?;
    if file.metadata()?.len() > limit {
        bail!("Structured input exceeds parser limit of {limit} bytes");
    }
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        bail!("Structured input exceeds parser limit");
    }
    Ok(text)
}

#[test]
fn oversized_table_expansion_is_rejected() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let library = Library::open(folder.path())?;
    let mut config = Config::default();
    config.processing.pipeline = "fast".into();
    let html = folder.path().join("ragged.html");
    std::fs::write(
        &html,
        "<table><tr><td rowspan=1000>A</td><td colspan=1000>B</td></tr></table>",
    )?;
    let docx = folder.path().join("overflow.docx");
    let mut archive = zip::ZipWriter::new(File::create(&docx)?);
    archive.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )?;
    archive.write_all(br#"<document><body><tbl><tr><tc/><tc><gridSpan val="4294967295"/></tc></tr></tbl></body></document>"#)?;
    archive.finish()?;
    for path in [html, docx] {
        let job = library.enqueue(&path, folder.path(), &config)?;
        library.start(job)?;
        let error =
            extract_file(&library, job, "table", &path, &format(&path), &config, None).unwrap_err();
        assert!(error.to_string().contains("table exceeds"), "{error}");
    }
    Ok(())
}
