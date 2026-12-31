//! Native filesystem boundary. Existing files are never replaced.
#![forbid(unsafe_code)]

pub mod assets;
pub mod budget;
pub mod catalog;
pub mod config;
pub mod credentials;
pub mod editorial;
pub mod export;
pub mod extract;
pub mod fast;
pub mod hands;
pub mod inference;
pub mod ocr;
pub mod office;
pub mod parse;
pub mod parse_outputs;
pub mod passage;
pub mod pipeline;
pub mod profile;
pub mod provider;
pub mod store;
pub mod structure;
pub mod studio;

use librarian_app::{AppError, InputFormat, convert};
use librarian_core::{MAX_SOURCE_BYTES, RenderedDocument};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum NativeError {
    #[error("Unsupported input format; convert and inspect accept .txt, .md and .markdown")]
    UnsupportedFormat,
    #[error("Output document must have a .md extension")]
    OutputFormat,
    #[error("Input exceeds the {MAX_SOURCE_BYTES}-byte limit of convert and inspect")]
    TooLarge,
    #[error("Input is not UTF-8: {0}")]
    Encoding(#[from] std::string::FromUtf8Error),
    #[error(transparent)]
    Application(#[from] AppError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(
        "File was published at {path}, but directory durability could not be confirmed: {error}"
    )]
    PublishedNotDurable { path: PathBuf, error: io::Error },
}

pub fn convert_file(path: &Path) -> Result<RenderedDocument, NativeError> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = match extension.as_str() {
        "txt" => InputFormat::Text,
        "md" | "markdown" => InputFormat::Markdown,
        _ => return Err(NativeError::UnsupportedFormat),
    };
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_SOURCE_BYTES as u64 {
        return Err(NativeError::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take(MAX_SOURCE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(NativeError::TooLarge);
    }
    Ok(convert(format, String::from_utf8(bytes)?)?)
}

/// Stage in the destination directory, sync, and publish without replacing a file.
pub fn write_new_markdown(path: &Path, markdown: &str) -> Result<(), NativeError> {
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("md"))
    {
        return Err(NativeError::OutputFormat);
    }
    write_new_file(path, markdown.as_bytes())
}

/// Publish a staged file without replacing an existing path. Volumes such as
/// exFAT lack both hard links and an exclusive rename. On those volumes the
/// final file is reserved with exclusive creation before copying any bytes.
pub fn persist_new(temporary: NamedTempFile, path: &Path) -> io::Result<()> {
    try_persist_new(temporary, path).map_err(|failure| failure.error)
}

fn try_persist_new(temporary: NamedTempFile, path: &Path) -> Result<(), tempfile::PersistError> {
    if let Err(error) = temporary.as_file().sync_all() {
        return Err(tempfile::PersistError {
            error,
            file: temporary,
        });
    }
    publish_synced(temporary, path)
}

fn publish_synced(temporary: NamedTempFile, path: &Path) -> Result<(), tempfile::PersistError> {
    match temporary.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(failure) if unsupported_publish(&failure.error) => copy_new(&failure.file, path)
            .map_err(|error| tempfile::PersistError {
                error,
                file: failure.file,
            }),
        Err(failure) => Err(failure),
    }
}

fn unsupported_publish(error: &io::Error) -> bool {
    #[cfg(target_os = "macos")]
    if error.raw_os_error() == Some(libc::ENOTSUP) {
        // Darwin distinguishes ENOTSUP from EOPNOTSUPP. Rust classifies only
        // the latter as Unsupported. exFAT returns the former for hard links.
        return true;
    }
    error.kind() == io::ErrorKind::Unsupported
}

fn copy_new(temporary: &NamedTempFile, path: &Path) -> io::Result<()> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut source = temporary.reopen()?;
    let mut destination = options.open(path)?;
    io::copy(&mut source, &mut destination)
        .and_then(|_| destination.sync_all())
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Incomplete copy at {}: {error}", path.display()),
            )
        })
}

/// Durable no-clobber publication for any derived artifact.
pub fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), NativeError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    studio::check_output_folder(parent).map_err(io::Error::other)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    persist_new(temporary, path)?;
    #[cfg(unix)]
    File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| NativeError::PublishedNotDurable {
            path: path.to_owned(),
            error,
        })?;
    Ok(())
}
