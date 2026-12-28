//! Print advisory pixel evidence for a single scanned image and its
//! matching parse --ocr --words output. The input files stay untouched.
use anyhow::{Context, Result, ensure};
use image::GenericImageView;
use librarian_core::layout::PageInput;
use librarian_native::ocr::ruled;
use serde::Deserialize;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

fn bounded(path: &Path) -> Result<Vec<u8>> {
    const MAX: u64 = 64 * 1024 * 1024;
    let mut data = Vec::new();
    std::fs::File::open(path)?
        .take(MAX + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= MAX, "Input exceeds 64 MiB");
    Ok(data)
}

#[derive(Deserialize)]
struct Input {
    source_blake3: String,
    pages: Vec<PageInput>,
}

fn main() -> Result<()> {
    let mut args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let local = args
        .last()
        .is_some_and(|a| a.as_os_str() == "--local-thresholds");
    let grouped = args.last().is_some_and(|a| a.as_os_str() == "--grouped");
    let touching = args.last().is_some_and(|a| a.as_os_str() == "--touching");
    let study = args
        .last()
        .is_some_and(|a| a.as_os_str() == "--window-study");
    if grouped || local || touching || study {
        args.pop();
    }
    ensure!(
        (2..=3).contains(&args.len())
            && !args
                .get(2)
                .is_some_and(|a| a.to_string_lossy().starts_with("--")),
        "Usage: ruled_review IMAGE LAYOUT_JSON [LANGUAGE] [--local-thresholds|--grouped|--touching|--window-study]"
    );
    let language = match args.get(2) {
        Some(arg) => arg.to_str().context("Language must be UTF-8")?,
        None => "eng",
    };
    let data = bounded(&args[0])?;
    let input: Input = serde_json::from_slice(&bounded(&args[1])?)?;
    ensure!(
        blake3::hash(&data).to_hex().as_str() == input.source_blake3,
        "Layout belongs to a different source"
    );
    let [page] = input.pages.as_slice() else {
        anyhow::bail!("Expected one page");
    };
    let reader =
        || image::ImageReader::with_format(io::Cursor::new(&data), image::ImageFormat::Png);
    let (width, height) = reader().into_dimensions()?;
    ensure!(
        width.max(height) <= 12000 && u64::from(width) * u64::from(height) <= 40_000_000,
        "PNG exceeds the review size limit"
    );
    let image = reader().decode()?;
    ensure!(
        !image.color().has_alpha() || image.pixels().all(|(_, _, p)| p[3] == 255),
        "Expected an opaque page"
    );
    let gray = image.into_luma8();
    let read = if local {
        ruled::review_with_local_thresholds
    } else {
        ruled::review_with_digits
    };
    let (cells, page_matches, evidence) = if grouped {
        let (cells, matches, checks) = ruled::review_with_groups(&gray, page, language)?;
        (
            cells,
            matches,
            Some(("group_checks", serde_json::to_value(checks)?)),
        )
    } else if touching {
        let (cells, matches, checks) = ruled::review_with_touching(&gray, page, language)?;
        (
            cells,
            matches,
            Some(("touch_checks", serde_json::to_value(checks)?)),
        )
    } else if study {
        let (cells, matches, pairs) = ruled::review_window_study(&gray, page, language)?;
        (
            cells,
            matches,
            Some(("window_study", serde_json::to_value(pairs)?)),
        )
    } else {
        let (cells, matches) = read(&gray, page, language)?;
        (cells, matches, None)
    };
    let mut output = serde_json::json!({
        "source_blake3": input.source_blake3,
        "width": gray.width(),
        "height": gray.height(),
        "cells": cells,
        "page_matches": page_matches,
    });
    if let Some((key, checks)) = evidence {
        output[key] = checks;
    }
    if local {
        output["local_thresholds"] = true.into();
    }
    serde_json::to_writer(io::stdout().lock(), &output)?;
    Ok(())
}
