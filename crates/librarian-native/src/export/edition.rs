//! Re-export a finished job from its accepted blocks and original metadata.
mod assets;
pub(super) use assets::{Images, copy_assets};
mod okf;
pub(crate) use okf::publish_directory;
mod text;

use super::{Edition, stream_digest};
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
    #[serde(serialize_with = "crate::studio::serialize_report_path")]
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
    crate::studio::check_output_folder(&folder)?;
    let mut base = folder.join(edition.filename(output)?);
    let mut buffer = Vec::new();
    let images = edition.render(
        &mut buffer,
        (format == Format::Md).then_some(output),
        |_| Ok(()),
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
            copy_assets(library, &folder, images.resolve(&markdown), || Ok(()))?;
            publish_bytes(&base, markdown.as_bytes())?
        }
        Format::Txt => {
            base.set_extension("txt");
            publish_bytes(&base, text::listenable(&markdown).as_bytes())?
        }
        Format::Okf => {
            base.set_extension("okf");
            okf::publish(&base, &edition, &markdown, images.resolve(&markdown))?
        }
    };
    Ok(Receipt {
        job,
        document,
        format,
        path,
    })
}

pub(crate) fn markdown_assets(markdown: &str) -> BTreeSet<String> {
    Parser::new_ext(markdown, librarian_core::markdown_options())
        .filter_map(|event| match event {
            Event::Start(Tag::Image { dest_url, .. }) if dest_url.starts_with("assets/") => {
                Some(dest_url.into_string())
            }
            _ => None,
        })
        .collect()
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
        Ok(metadata) if metadata.is_file() => {
            let mut options = File::options();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.share_mode(1); // FILE_SHARE_READ only during comparison
            }
            let mut input = options.open(path)?;
            if !input.metadata()?.is_file() || stream_digest(&mut input)? != digest {
                return Ok(false);
            }
            // A previous exclusive copy could have failed at its final
            // sync. Ensure even matching bytes make it to the filesystem.
            // The publication's directory sync follows on this volume.
            #[cfg(unix)]
            {
                #[cfg(target_os = "macos")]
                rustix::fs::fsync(&input)?;
                #[cfg(not(target_os = "macos"))]
                input.sync_all()?;
                assets::same_node(&input, path)?;
            }
            Ok(true)
        }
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
            Ok(_) if same(&path)? => {
                sync_dir(path.parent().context("Missing export destination")?)?;
                return Ok(path);
            }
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
                    sync_dir(path.parent().context("Missing export destination")?)?;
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
            persist_new(staged, path)
        },
    )
}
