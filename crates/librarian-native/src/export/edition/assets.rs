//! Publish the image members before the document that references them.
//! No destination file is replaced, including during a retry.
use super::{same_file, sync_dir};
use crate::{export::stream_digest, store::Library};
use anyhow::{Context, Result, ensure};
use librarian_core::corpus::Content;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

/// Only the accepted figure or retained source evidence can name workspace
/// files. A URL in Markdown is not a grant to read another job's images.
#[derive(Default)]
pub(in crate::export) struct Images {
    figures: BTreeSet<String>,
    retained: BTreeSet<String>,
    markup: bool,
}

impl Images {
    pub(in crate::export) fn observe(
        &mut self,
        block: &librarian_core::corpus::Segment,
        library: &Library,
        document: Option<&str>,
    ) -> Result<()> {
        match &block.content {
            Content::Figure { asset, .. } => {
                self.figures.insert(asset.clone());
            }
            Content::Markdown { text } | Content::MarkdownProse { text } => {
                self.markup |= text.contains('!');
            }
            _ => {}
        }
        for e in &block.evidence {
            if let Some(name) = &e.asset {
                self.retained.insert(format!("assets/{name}"));
            } else if let (Some(doc), Some(n)) = (document, e.ordinal)
                && e.observation.starts_with("unresolved-")
                && e.observation == format!("unresolved-{n}")
                && e.layout_asset.is_none()
                && matches!(
                    &block.content,
                    Content::Markdown { .. } | Content::MarkdownProse { .. }
                )
            {
                // Older fast editions retain only the observation address for
                // a page with no OCR. Resolve its original frame by address,
                // independently of any URL supplied by the Markdown.
                use rusqlite::OptionalExtension;
                let name: Option<String> = library
                    .db
                    .query_row(
                        "SELECT json_extract(payload,'$.visuals[0].asset') FROM observations
                     WHERE document=? AND ordinal=? AND json_extract(payload,'$.page')=?
                       AND json_extract(payload,'$.method')='image-frame'
                       AND json_array_length(payload,'$.visuals')=1
                       AND json_extract(payload,'$.visuals[0].purpose')='page'
                       AND json_extract(payload,'$.visuals[0].replace_page')=1",
                        rusqlite::params![doc, i64::try_from(n)?, e.page],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(name) = name {
                    self.retained.insert(format!("assets/{name}"));
                }
            }
        }
        Ok(())
    }

    fn needs_scan(&self) -> bool {
        self.markup && !self.retained.is_subset(&self.figures)
    }

    // Resolve cross-block references against one complete edition. Preserve
    // a typed figure's real filename, not its percent-escaped display URL.
    pub(in crate::export) fn resolve(mut self, markdown: &str) -> BTreeSet<String> {
        if self.needs_scan() {
            self.figures.extend(
                super::markdown_assets(markdown)
                    .into_iter()
                    .filter(|name| self.retained.contains(name)),
            );
        }
        self.figures
    }

    pub(in crate::export) fn staged(
        self,
        file: &mut File,
        active: impl Fn() -> Result<()>,
    ) -> Result<BTreeSet<String>> {
        if !self.needs_scan() {
            return Ok(self.figures);
        }
        // Read the held file, never its path. Bound each read and keep the
        // cancellation point even for a long uninterrupted chapter.
        let size = usize::try_from(file.stream_position()?)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(size)
            .context("Cannot reserve space for Markdown image references")?;
        file.rewind()?;
        for start in (0..size).step_by(64 * 1024) {
            active()?;
            bytes.resize(size.min(start.saturating_add(64 * 1024)), 0);
            file.read_exact(&mut bytes[start..])?;
        }
        ensure!(
            file.read(&mut [0])? == 0,
            "The staged Markdown grew during export"
        );
        active()?;
        let names = self.resolve(std::str::from_utf8(&bytes)?);
        active()?;
        Ok(names)
    }
}

/// Bound open descriptors even on large illustrated books. On other systems
/// keep one file at a time and use the ordinary per-file full sync.
const BATCH: usize = if cfg!(target_os = "macos") { 16 } else { 1 };

struct Pending {
    file: Option<NamedTempFile>,
    destination: PathBuf,
    digest: String,
}

#[cfg(unix)]
impl Drop for Pending {
    fn drop(&mut self) {
        // A renamed assets directory or replaced temporary name must not
        // make an interrupted batch unlink someone else's file on drop.
        if let Some(file) = &mut self.file
            && same_node(file.as_file(), file.path()).is_err()
        {
            file.disable_cleanup(true);
        }
    }
}

#[cfg(unix)]
pub(super) fn same_node(file: &File, path: &Path) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let held = file.metadata()?;
    let named = path.symlink_metadata()?;
    ensure!(
        (held.dev(), held.ino()) == (named.dev(), named.ino()),
        "The asset destination changed during export"
    );
    Ok(())
}

fn flush(pending: &mut Vec<Pending>) -> Result<()> {
    let Some(last) = pending.last() else {
        return Ok(());
    };
    // Darwin has already fsynced each private file on this volume. Ask
    // for the drive flush before installing any name in this batch.
    last.file
        .as_ref()
        .context("Missing staged image")?
        .as_file()
        .sync_all()?;
    for mut entry in pending.drain(..) {
        let file = entry.file.as_mut().context("Missing staged image")?;
        file.as_file_mut().rewind()?;
        ensure!(
            stream_digest(file.as_file_mut())? == entry.digest,
            "The workspace image changed during export"
        );
        #[cfg(unix)]
        same_node(file.as_file(), file.path())?;
        let destination = &entry.destination;
        let file = entry.file.take().context("Missing staged image")?;
        // publish_synced retains the exclusive-copy fallback and its own
        // destination sync on volumes without exclusive rename or links.
        match crate::publish_synced(file, destination) {
            Ok(()) => {}
            Err(failure)
                if failure.error.kind() == io::ErrorKind::AlreadyExists
                    && same_file(destination, &entry.digest)? => {}
            Err(failure) if failure.error.kind() == io::ErrorKind::AlreadyExists => {
                anyhow::bail!(
                    "A different or incomplete file occupies {}. Preserve it and choose a different output folder, or move the file aside before retrying.",
                    destination.display()
                );
            }
            Err(failure) => {
                return Err(failure.error).with_context(|| {
                    format!("Cannot publish workspace image {}", destination.display())
                });
            }
        }
    }
    Ok(())
}

fn verified_input<'a>(library: &Library, asset: &'a str) -> Result<(&'a str, File, String)> {
    let name = asset
        .strip_prefix("assets/")
        .context("Expected an image in assets/")?;
    ensure!(
        !name.is_empty() && !name.contains(['/', '\\', ':']) && !matches!(name, "." | ".."),
        "Invalid local image reference: {asset}"
    );
    let source = crate::passage::asset_path(library, name)?;
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let mut input = options.open(&source)?;
    ensure!(
        input.metadata()?.is_file(),
        "A workspace image is no longer a regular file"
    );
    let digest = stream_digest(&mut input)?;
    if let Some(expected) = name.split(['.', '-']).next()
        && expected.len() == 64
        && expected.bytes().all(|b| b.is_ascii_hexdigit())
    {
        ensure!(
            digest.eq_ignore_ascii_case(expected),
            "Workspace image differs from its recorded hash: {asset}"
        );
    }
    Ok((name, input, digest))
}

// Existing bundles can be compared to the workspace without publishing
// a second private copy of every image first. Require the exact name set.
pub(super) fn same_assets(
    library: &Library,
    dir: &Path,
    assets: &BTreeSet<String>,
) -> Result<bool> {
    let mut count = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            return Ok(false);
        };
        let relative = format!("assets/{name}");
        if !entry.file_type()?.is_file() || !assets.contains(&relative) {
            return Ok(false);
        }
        let (_, _, digest) = verified_input(library, &relative)?;
        if !same_file(&entry.path(), &digest)? {
            return Ok(false);
        }
        count += 1;
    }
    if count != assets.len() {
        return Ok(false);
    }
    sync_dir(dir)?;
    Ok(true)
}

pub(in crate::export) fn copy_assets(
    library: &Library,
    destination: &Path,
    names: BTreeSet<String>,
    mut check: impl FnMut() -> Result<()>,
) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let dir = destination.join("assets");
    crate::studio::check_output_folder(&dir)?;
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dir.symlink_metadata()?.is_dir() => {}
        Err(e) => return Err(e).with_context(|| format!("Cannot create {}", dir.display())),
    }
    #[cfg(unix)]
    let held = {
        use std::os::unix::fs::OpenOptionsExt;
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(&dir)?
    };
    let mut pending = Vec::with_capacity(BATCH);
    let mut installed = Vec::with_capacity(names.len());
    for asset in names {
        check()?;
        #[cfg(unix)]
        same_node(&held, &dir)?;
        let (name, mut input, digest) = verified_input(library, &asset)?;
        let path = dir.join(name);
        installed.push((path.clone(), digest.clone()));
        if same_file(&path, &digest)? {
            continue;
        }
        let mut file = tempfile::Builder::new()
            .prefix(".librarian-image-")
            .tempfile_in(&dir)?;
        input.rewind()?;
        io::copy(&mut input, &mut file)?;
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(
                file.as_file().metadata()?.dev() == held.metadata()?.dev(),
                "Asset batch crosses volumes"
            );
            rustix::fs::fsync(file.as_file())?;
        }
        pending.push(Pending {
            file: Some(file),
            destination: path,
            digest,
        });
        if pending.len() == BATCH {
            flush(&mut pending)?;
        }
    }
    check()?;
    #[cfg(unix)]
    same_node(&held, &dir)?;
    flush(&mut pending)?;
    // An earlier batch (or a reused file) could have changed while a
    // later one was being written. Check the entire set before handing
    // the document back to its publisher.
    for (path, digest) in installed {
        check()?;
        #[cfg(unix)]
        same_node(&held, &dir)?;
        ensure!(
            same_file(&path, &digest)?,
            "Published image changed during export: {}",
            path.display()
        );
    }
    check()?;
    // Also on reuse. An earlier writer may have published the correct
    // bytes but failed its final directory sync.
    #[cfg(unix)]
    {
        held.sync_all()?;
        same_node(&held, &dir)?;
    }
    sync_dir(destination)
}
