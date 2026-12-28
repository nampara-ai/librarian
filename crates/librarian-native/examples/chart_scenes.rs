//! Writes what the chart reader sees of each page, so that the reader can be
//! measured on many pages without opening the files again.
//!
//! cargo run --release -p librarian-native --example chart_scenes -- \
//!     --pdfium /path/to/libpdfium.so --out folder a.pdf b.pdf ...
use anyhow::{Context, Result};
use librarian_native::parse;
use std::path::{Path, PathBuf};

fn main() -> Result<()> {
    let mut library = None;
    let mut out = PathBuf::from(".");
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pdfium" => library = args.next().map(PathBuf::from),
            "--out" => out = args.next().context("--out needs a folder")?.into(),
            _ => files.push(PathBuf::from(arg)),
        }
    }
    std::fs::create_dir_all(&out)?;
    let engine = parse::pdfium(Path::new("."), library.as_deref())?;
    for file in files {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let mut input = match parse::pdf_drawing(&engine, &file) {
            Ok(input) => input,
            Err(e) => {
                eprintln!("{}: {e}", file.display());
                continue;
            }
        };
        for page in &mut input.pages {
            let Some(shapes) = page.shapes.take() else {
                eprintln!("{} page {}: too many shapes", file.display(), page.number);
                continue;
            };
            let scene = parse::scene::describe(page, &input.fonts, shapes);
            let scene = parse::scene::read(page, &scene).unwrap_or(scene);
            let name = if page.number == 1 {
                format!("{stem}.json")
            } else {
                format!("{stem}.{}.json", page.number)
            };
            std::fs::write(out.join(name), serde_json::to_vec(&scene)?)?;
        }
    }
    Ok(())
}
