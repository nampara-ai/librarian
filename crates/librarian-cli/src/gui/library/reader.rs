use super::{
    SAFE, Workspace, bounds, check_id, decode, existing_parent, output_folder, page, path,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use librarian_core::corpus::Content;
use librarian_native::{
    editorial::v2,
    export::{
        self,
        edition::{self, Format},
    },
    passage::{self, ImageTarget},
    store::{Job, Library, sql_params},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Browse {
    job: i64,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Passage {
    job: i64,
    block: u64,
    find: Option<String>,
    target: Option<String>,
    index: Option<usize>,
    revision: Option<String>,
    cell: Option<passage::DisplayCell>,
    witness: Option<String>,
    #[serde(default)]
    cell_offset: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Original {
    job: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Print {
    job: i64,
    #[serde(default)]
    offset: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    job: i64,
    format: String,
    destination: String,
    #[serde(default)]
    create_output: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feedback {
    job: i64,
    segment: String,
    replacement: String,
    reason: String,
}

fn edition_job(library: &Library, id: i64) -> Result<Job> {
    let job = library.job(check_id(id)?).context("No such edition")?;
    ensure!(
        matches!(job.status.as_str(), "complete" | "needs_review"),
        "Choose a published edition"
    );
    Ok(job)
}

pub(super) fn regular_file(path: &Path) -> Result<File> {
    let metadata = path
        .symlink_metadata()
        .context("Cannot find this output on disk")?;
    ensure!(
        metadata.is_file(),
        "Expected a regular file without a symbolic link"
    );
    let file = File::open(path).context("Cannot read the recorded file")?;
    let opened = file.metadata()?;
    ensure!(opened.is_file(), "Expected an ordinary file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            metadata.dev() == opened.dev() && metadata.ino() == opened.ino() && opened.nlink() == 1,
            "The recorded file was linked or replaced"
        );
    }
    Ok(file)
}

pub(super) fn verified_file(path: &Path, digest: &str) -> Result<File> {
    let mut file = regular_file(path)?;
    verify_digest(&mut file, digest)?;
    Ok(file)
}

pub(super) fn verify_digest(file: &mut File, digest: &str) -> Result<()> {
    let mut hash = blake3::Hasher::new();
    hash.update_reader(file)?;
    ensure!(
        hash.finalize().to_hex().as_str() == digest,
        "The Markdown file has changed. Open it in a local editor or export a new copy."
    );
    Ok(())
}

pub(super) fn chunk(mut file: File, offset: u64) -> Result<Value> {
    let bytes = file.metadata()?.len();
    ensure!(
        offset <= bytes && bytes <= SAFE,
        "Position is outside this file"
    );
    file.seek(SeekFrom::Start(offset))?;
    let mut data = Vec::new();
    file.take(256 * 1024).read_to_end(&mut data)?;
    let text = match std::str::from_utf8(&data) {
        Ok(text) => text,
        Err(e) if e.error_len().is_none() && offset + (data.len() as u64) < bytes => {
            std::str::from_utf8(&data[..e.valid_up_to()])?
        }
        Err(_) => bail!("Invalid UTF-8 or position inside a character"),
    };
    let end = offset + text.len() as u64;
    ensure!(
        end == bytes || end > offset,
        "The file changed while reading"
    );
    Ok(json!({"offset":offset,"next":(end<bytes).then_some(end),"bytes":bytes,"text":text}))
}

pub(super) fn allowed_output(w: &Workspace, job: &Job) -> bool {
    let Some(output) = job.output.as_deref().map(Path::new) else {
        return false;
    };
    let dest = Path::new(&job.destination);
    dest.is_absolute()
        && output.parent() == Some(dest)
        && output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        && (w.trusted
            || dest.starts_with(&w.library.root)
            || w.destinations.get(&job.id).is_some_and(|d| d == dest))
        && dest.canonicalize().is_ok_and(|actual| actual == dest)
        && output.symlink_metadata().is_ok_and(|m| m.is_file())
}

fn published(w: &Workspace, params: Value) -> Result<Value> {
    let library = &w.library;
    let args: Print = decode(params)?;
    let job = edition_job(library, args.job)?;
    ensure!(
        allowed_output(w, &job),
        "This edition has no accessible output in the selected workspace. Export it to a folder you choose."
    );
    let output = job.output.context("This job has no output file")?;
    let path = Path::new(&output);
    let digest: String = library
        .db
        .query_row(
            "SELECT digest FROM publications WHERE job=? AND path=? AND state='published'",
            sql_params![args.job, output],
            |row| row.get(0),
        )
        .context("The publication record is missing. Re-export this edition.")?;
    chunk(verified_file(path, &digest)?, args.offset)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    job: i64,
    block: u64,
    revision: String,
    fragment: String,
}

fn resolve_link(library: &Library, args: Reference) -> Result<Value> {
    let id = edition_job(library, args.job)?.id;
    let key = &args.fragment;
    let note = key.strip_prefix("note:");
    ensure!(
        note.is_some_and(|id| !id.is_empty()
            && id.len() <= 256
            && id.trim() == id
            && !id.contains(['[', ']', '\\', '"'])
            && !id.chars().any(char::is_control))
            || key
                .strip_prefix("lib-")
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
        "Invalid reference"
    );
    let from = library
        .accepted(id, args.block)?
        .context("Reference is no longer available")?;
    let body = export::body_block(&from, args.block, false, false)?.1;
    let (present, needle) = match note {
        Some(label) => (
            passage::footnote_locations(&body, label).0,
            format!("[^{label}]"),
        ),
        None => (body.contains(&format!("](#{key})")), key.to_owned()),
    };
    ensure!(
        passage::revision(id, args.block, &from)? == args.revision
            && present
            && !matches!(from.content, Content::Code { .. }),
        "The reference changed. Reopen this edition."
    );
    let anchor = format!("<a id=\"{key}\"></a>");
    let mut statement = library.db.prepare(
        "SELECT ordinal FROM accepted WHERE job=? AND instr(payload,?) > 0 ORDER BY ordinal",
    )?;
    let mut found = None;
    for index in statement.query_map(sql_params![id, needle], |r| r.get::<_, i64>(0))? {
        let i = u64::try_from(index?)?;
        let block = library.accepted(id, i)?.context("Missing passage")?;
        if matches!(block.content, Content::Code { .. }) {
            continue;
        }
        let text = export::body_block(&block, i, false, false)?.1;
        let count = match note {
            Some(label) => passage::footnote_locations(&text, label).1,
            None => text.matches(&anchor).count(),
        };
        if count > 0 {
            ensure!(
                count == 1 && found.is_none(),
                "This reference has more than one destination."
            );
            found = Some((i, text));
        }
    }
    let (mut index, mut text) = found.context("The destination is missing from this edition.")?;
    let separate = target_only(&text);
    while target_only(&text) {
        index += 1;
        let next = library
            .accepted(id, index)?
            .context("No passage follows this reference.")?;
        text = export::body_block(&next, index, false, false)?.1;
    }
    let target = library
        .accepted(id, index)?
        .context("Missing destination")?;
    Ok(json!({"block":index,"revision":passage::revision(id,index,&target)?,"inline":!separate}))
}

fn target_only(mut text: &str) -> bool {
    text = text.trim();
    if text.is_empty() {
        return false;
    }
    while let Some(rest) = text.strip_prefix("<a id=\"lib-") {
        let Some((key, more)) = rest.split_once("\"></a>") else {
            return false;
        };
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return false;
        }
        text = more.trim_start();
    }
    text.is_empty()
}

fn browse(library: &Library, args: Browse) -> Result<Value> {
    let limit = bounds(args.offset, args.limit)?;
    let id = edition_job(library, args.job)?.id;
    let (total, continuous): (i64, bool) = library.db.query_row(
        "SELECT count(*),EXISTS(SELECT 1 FROM editorial_runs WHERE job=?1 AND version='editorial-v2') FROM accepted WHERE job=?1",
        [id],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let total = usize::try_from(total)?;
    let mut previous_list = args.offset > 0
        && args.offset < total
        && library
            .accepted(id, (args.offset - 1) as u64)?
            .is_some_and(|b| matches!(b.content, Content::ListItem { .. }));
    let blocks = (args.offset..total.min(args.offset.saturating_add(limit))).map(|ordinal| {
        let block = library
            .accepted(id, ordinal as u64)?
            .context("Missing accepted passage")?;
        let (separator, markdown, is_list) =
            export::body_block(&block, ordinal as u64, previous_list, continuous)?;
        previous_list = is_list;
        let page = block.evidence.iter().find_map(|e| e.source_page());
        let kind = match &block.content {
            Content::Prose { .. } => "prose",
            Content::Heading { .. } => "heading",
            Content::Markdown { .. } => "markdown",
            Content::MarkdownProse { .. } => "markdown_prose",
            Content::ListItem { .. } => "list_item",
            Content::Code { .. } => "code",
            Content::Equation { .. } => "equation",
            Content::Table { .. } => "table",
            Content::Figure { .. } => "figure",
            Content::Flowchart { .. } => "flowchart",
        };
        let figure=match &block.content{
            Content::Figure{alt,..}=>Some(alt),
            _=>None,
        };
        Ok(
            json!({"block":ordinal,"figure":figure,"markdown":markdown,"separator":separator,"kind":kind,
            "revision":passage::revision(id,ordinal as u64,&block)?,
            "page":page,"findings":block.findings}),
        )
    });
    page(blocks, args.offset, total)
}

fn reviews(library: &Library, args: Browse) -> Result<Value> {
    let id = edition_job(library, args.job)?.id;
    let limit = bounds(args.offset, args.limit)?;
    let total=library.db.query_row(
        "SELECT count(*) FROM editorial_stages WHERE job=? AND stage='review' AND CAST(unit AS INTEGER)>0",
        [id],|r|r.get::<_,i64>(0))?;
    let total = usize::try_from(total)?;
    let mut q = library.db.prepare(
        "SELECT unit,json_extract(payload,'$.emitted') FROM editorial_stages
         WHERE job=? AND stage='review' AND CAST(unit AS INTEGER)>0
         ORDER BY CAST(unit AS INTEGER) LIMIT ? OFFSET ?",
    )?;
    let rows = q.query_map(sql_params![id, limit as i64, args.offset as i64], |row| {
        let unit = row.get::<_, String>(0)?;
        let markdown = row.get::<_, String>(1)?;
        Ok(json!({"segment":format!("review:{unit}"),"markdown":markdown}))
    })?;
    page(rows.map(|r| r.map_err(Into::into)), args.offset, total)
}

fn raster(library: &Library, path: &Path) -> Result<Value> {
    let assets = library.root.join("assets");
    ensure!(
        path.parent() == Some(&assets) && assets.canonicalize()? == assets,
        "Unexpected evidence location"
    );
    let file = regular_file(path)?;
    ensure!(
        file.metadata()?.len() <= 128 * 1024 * 1024,
        "This image is too large to preview"
    );
    let reader = image::ImageReader::new(std::io::BufReader::new(file)).with_guessed_format()?;
    let (width, height) = reader.into_dimensions()?;
    ensure!(
        u64::from(width) * u64::from(height) <= 64_000_000,
        "Open the original to inspect this large image"
    );
    let reader = image::ImageReader::new(std::io::BufReader::new(regular_file(path)?))
        .with_guessed_format()?;
    let mut image = reader.decode()?;
    if width.max(height) > 2048 {
        image = image.thumbnail(2048, 2048);
    }
    loop {
        let mut encoded = Cursor::new(Vec::new());
        image.write_to(&mut encoded, image::ImageFormat::Png)?;
        if encoded.get_ref().len() <= 4 * 1024 * 1024 {
            let url = format!(
                "data:image/png;base64,{}",
                STANDARD.encode(encoded.get_ref())
            );
            return Ok(json!({"data_url":url,"width":image.width(),"height":image.height()}));
        }
        let side = image.width().max(image.height()) * 3 / 4;
        ensure!(side > 0, "Cannot resize the evidence image");
        image = image.thumbnail(side, side);
    }
}

fn witness(p: &passage::Passage, target: ImageTarget) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    hash.update(p.revision.as_bytes());
    hash.update(p.original_blake3.as_bytes());
    match target {
        ImageTarget::Cell(i) => serde_json::to_writer(
            &mut hash,
            p.matching_cells
                .get(i)
                .context("Select a table cell again")?,
        )?,
        ImageTarget::Source(i) => serde_json::to_writer(
            &mut hash,
            p.sources.get(i).context("Select a source again")?,
        )?,
    }
    Ok(hash.finalize().to_hex().to_string())
}

fn passage(w: &Workspace, params: Value, image: bool) -> Result<Value> {
    let library = &w.library;
    let args: Passage = decode(params)?;
    let job = edition_job(library, args.job)?;
    let id = job.id;
    ensure!(
        args.block <= SAFE && args.find.as_ref().is_none_or(|s| s.len() <= 1024),
        "Use a valid block and a phrase up to 1,024 bytes"
    );
    let mut p = library.passage_at(id, args.block, args.find.as_deref(), args.cell)?;
    ensure!(
        args.revision.as_deref() == Some(&p.revision)
            || (args.revision.is_none() && args.cell.is_none() && !image),
        "This edition changed. Reopen it to inspect the new text."
    );
    if image {
        let index = args
            .index
            .context("Select a source image or matching cell")?;
        let target = match args.target.as_deref() {
            Some("cell") if args.cell.is_some() || p.find.is_some() => ImageTarget::Cell(index),
            Some("source") => ImageTarget::Source(index),
            _ => bail!("Select a source or search for a table value first"),
        };
        let expected = witness(&p, target)?;
        ensure!(
            args.witness.as_deref() == Some(&expected),
            "The source changed. Select it again."
        );
        let path = passage::image_path(library, &p, target)?;
        return raster(library, &path);
    }
    ensure!(
        args.index.is_none() && args.target.is_none() && args.witness.is_none(),
        "Choose Image to render source evidence"
    );
    let total = p.matching_cells.len();
    ensure!(
        args.cell_offset <= total,
        "Reopen this passage to refresh the matches."
    );
    let end = total.min(args.cell_offset.saturating_add(60));
    p.matching_cells.truncate(end);
    p.matching_cells.drain(..args.cell_offset);
    let mut value = serde_json::to_value(&p)?;
    value["cell_count"] = json!(total);
    value["cell_offset"] = json!(args.cell_offset);
    if !allowed_output(w, &job) || job.output.as_deref() != Some(p.edition_path.as_str()) {
        value["edition_path"] = Value::Null;
    }
    if let Some(map) = value.as_object_mut() {
        map.remove("image_path");
    }
    for (i, source) in p.sources.iter().enumerate() {
        let item = &mut value["sources"][i];
        item["has_image"] = json!(p.source_has_image(source));
        item["witness"] = json!(witness(&p, ImageTarget::Source(i))?);
        if let Some(map) = item.as_object_mut() {
            map.remove("asset");
            map.remove("layout_asset");
        }
    }
    if let Some(cells) = value["matching_cells"].as_array_mut() {
        for (i, cell) in cells.iter_mut().enumerate() {
            cell["has_image"] = json!(p.cell_has_image(&p.matching_cells[i]));
            cell["witness"] = json!(witness(&p, ImageTarget::Cell(i))?);
            if let Some(map) = cell.as_object_mut() {
                map.remove("layout_asset");
            }
        }
    }
    Ok(value)
}

pub(super) fn request(w: &Workspace, action: &str, params: Value) -> Result<Value> {
    let library = &w.library;
    match action {
        "search" => {
            let args: Search = decode(params)?;
            let limit = args.limit.unwrap_or(30);
            ensure!(
                (1..=1000).contains(&limit) && args.query.len() <= 1024,
                "Search accepts 1–1,000 hits and up to 1,024 bytes"
            );
            let hits = library.search(&args.query, limit)?;
            Ok(json!({"hits":hits}))
        }
        "reader" => browse(library, decode(params)?),
        "reader_link" => resolve_link(library, decode(params)?),
        "print" => published(w, params),
        "passage" | "image" => passage(w, params, action == "image"),
        "original" => {
            let args: Original = decode(params)?;
            let job = library.job(check_id(args.job)?)?;
            let input = library
                .retained_input(&job)?
                .context("No retained original yet")?;
            Ok(
                json!({"path":library.root.join("originals").join(input.original),"blake3":input.digest}),
            )
        }
        "export" => {
            let args: Export = decode(params)?;
            edition_job(library, args.job)?;
            let format = match args.format.as_str() {
                "md" => Format::Md,
                "txt" => Format::Txt,
                "okf" => Format::Okf,
                _ => bail!("Choose md, txt or okf"),
            };
            let config = w.config()?;
            let folder = existing_parent(&path(&args.destination)?)?;
            ensure!(
                folder == library.root || !super::imports::managed(&library.root, &folder),
                "Choose an output folder outside managed storage"
            );
            let folder = output_folder(&folder, args.create_output)?;
            let receipt = edition::export(library, args.job, format, &folder, &config.output)?;
            Ok(serde_json::to_value(receipt)?)
        }
        "reviews" => reviews(library, decode(params)?),
        "feedback" => {
            let args: Feedback = decode(params)?;
            edition_job(library, args.job)?;
            ensure!(
                !args.reason.trim().is_empty()
                    && args.reason.len() <= 4096
                    && args.replacement.len() <= 128 * 1024,
                "Include a reason up to 4 KiB and replacement up to 128 KiB"
            );
            let id = v2::feedback(
                library,
                args.job,
                &args.segment,
                &args.replacement,
                &args.reason,
            )?;
            Ok(
                json!({"job":args.job,"segment":args.segment,"feedback_id":id,"publication_changed":false}),
            )
        }
        _ => bail!("Unknown reading action"),
    }
}
