//! Re-export a finished job from its accepted blocks and original metadata.
mod okf;
pub(crate) use okf::publish_directory;
mod text;

use super::{Edition, file_digest};
use crate::{config::Output, persist_new, store::Library};
use anyhow::{Context, Result, bail};
use fs2::FileExt;
use pulldown_cmark::{Event, Parser, Tag};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Md,
    Txt,
    Okf,
}

impl std::str::FromStr for Format {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "md" | "markdown" => Ok(Self::Md),
            "txt" | "text" => Ok(Self::Txt),
            "okf" => Ok(Self::Okf),
            _ => Err("Choose md, txt or okf".into()),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Receipt {
    pub job: i64,
    pub document: String,
    pub format: Format,
    pub path: PathBuf,
}

pub fn export(
    library: &Library,
    job: i64,
    format: Format,
    folder: &Path,
    output: &Output,
) -> Result<Receipt> {
    let state = library.job(job)?;
    if !matches!(state.status.as_str(), "complete" | "needs_review") {
        bail!("Only completed jobs can be re-exported");
    }
    let document = state
        .document
        .clone()
        .context("Edition has no document identity")?;
    let edition = Edition::load(library, state)?;
    let folder = folder
        .canonicalize()
        .with_context(|| format!("Cannot open destination {}", folder.display()))?;
    if !folder.is_dir() {
        bail!("Destination is not a folder: {}", folder.display());
    }
    let mut base = folder.join(edition.filename(output)?);
    let mut buffer = Vec::new();
    edition.render(
        &mut buffer,
        (format == Format::Md).then_some(output),
        |_, _| Ok(()),
    )?;
    let markdown = String::from_utf8(buffer)?;

    // Serialize filename selection across CLI and TUI exports on filesystems
    // which implement no-replace publication by an exclusive creation.
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(library.root.join("edition-export.lock"))?;
    FileExt::lock_exclusive(&lock)?;
    let path = match format {
        Format::Md => {
            for asset in markdown_assets(&markdown) {
                copy_asset(library, &folder, &asset)?;
            }
            publish_bytes(&base, markdown.as_bytes())?
        }
        Format::Txt => {
            base.set_extension("txt");
            publish_bytes(&base, text::listenable(&markdown).as_bytes())?
        }
        Format::Okf => {
            base.set_extension("okf");
            okf::publish(&base, &edition, &markdown)?
        }
    };
    Ok(Receipt {
        job,
        document,
        format,
        path,
    })
}

pub(super) fn markdown_assets(markdown: &str) -> BTreeSet<String> {
    Parser::new_ext(markdown, librarian_core::markdown_options())
        .filter_map(|event| match event {
            Event::Start(Tag::Image { dest_url, .. }) if dest_url.starts_with("assets/") => {
                Some(dest_url.into_string())
            }
            _ => None,
        })
        .collect()
}

pub(super) fn copy_asset(library: &Library, destination: &Path, asset: &str) -> Result<()> {
    let name = asset
        .strip_prefix("assets/")
        .context("Expected an image in assets/")?;
    if name.is_empty() || name.contains(['/', '\\', ':']) || matches!(name, "." | "..") {
        bail!("Invalid local image reference: {asset}");
    }
    let source = crate::passage::asset_path(library, name)?;
    let digest =
        file_digest(&source).with_context(|| format!("Cannot read workspace image {asset}"))?;
    if let Some(expected) = name.split(['.', '-']).next()
        && expected.len() == 64
        && expected.bytes().all(|b| b.is_ascii_hexdigit())
        && !digest.eq_ignore_ascii_case(expected)
    {
        bail!("Workspace image differs from its recorded hash: {asset}");
    }
    let assets = destination.join("assets");
    match fs::create_dir(&assets) {
        Ok(()) => {}
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(&assets)?.is_dir() => {}
        Err(e) => return Err(e).with_context(|| format!("Cannot create {}", assets.display())),
    }
    let path = assets.join(name);
    if same_file(&path, &digest)? {
        return Ok(());
    }
    let mut staged = tempfile::NamedTempFile::new_in(&assets)?;
    io::copy(&mut File::open(source)?, &mut staged)?;
    staged.as_file().sync_all()?;
    if file_digest(staged.path())? != digest {
        bail!("The workspace image changed while exporting: {asset}");
    }
    match persist_new(staged, &path) {
        Ok(()) => sync_dir(&assets),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && same_file(&path, &digest)? => Ok(()),
        Err(e) => {
            Err(e).with_context(|| format!("Cannot publish workspace image {}", path.display()))
        }
    }
}

fn sync_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub(super) fn same_file(path: &Path, digest: &str) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(file_digest(path)? == digest),
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Reuse an identical result, or follow the publication's numbered-copy convention.
fn publish_unique(
    base: &Path,
    mut same: impl FnMut(&Path) -> Result<bool>,
    mut create: impl FnMut(&Path) -> io::Result<()>,
) -> Result<PathBuf> {
    let stem = base
        .file_stem()
        .context("Missing export filename")?
        .to_string_lossy();
    let ext = base
        .extension()
        .context("Missing export extension")?
        .to_string_lossy();
    for n in 1..=100_000 {
        let path = if n == 1 {
            base.to_owned()
        } else {
            base.with_file_name(format!("{stem} ({n}).{ext}"))
        };
        match fs::symlink_metadata(&path) {
            Ok(_) if same(&path)? => return Ok(path),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        match create(&path) {
            Ok(()) => {
                sync_dir(path.parent().context("Missing export destination")?)?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if same(&path)? {
                    return Ok(path);
                }
            }
            Err(e) => return Err(e).with_context(|| format!("Cannot publish {}", path.display())),
        }
    }
    bail!("Too many conflicting export filenames")
}

fn publish_bytes(base: &Path, bytes: &[u8]) -> Result<PathBuf> {
    let folder = base.parent().context("Missing export destination")?;
    let digest = blake3::hash(bytes).to_hex();
    publish_unique(
        base,
        |path| same_file(path, &digest),
        |path| {
            let mut staged = tempfile::NamedTempFile::new_in(folder)?;
            staged.write_all(bytes)?;
            staged.as_file().sync_all()?;
            persist_new(staged, path)
        },
    )
}
