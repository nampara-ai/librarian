//! Print what the judge of bold and italic type sees of each word on a scan.
//!
//! usage: face_traits LIBPDFIUM < LIST
//!
//! LIST has lines PDF<TAB>LAYOUT_JSON, where LAYOUT_JSON was written by
//! `librarian parse --words`. One line of JSON is printed for each page: name,
//! page, and words as [text, x, y, width, height, bold, italic, traits], where
//! bold and italic are the judgment of the trees that this program was built with.
use anyhow::{Context, Result};
use librarian_core::layout::PageInput;
use librarian_native::parse;
use serde_json::{Value, json};
use std::{io::BufRead, path::Path};

fn main() -> Result<()> {
    let engine = std::env::args()
        .nth(1)
        .context("usage: face_traits LIBPDFIUM < LIST")?;
    let pdfium = parse::pdfium(Path::new("."), Some(Path::new(&engine)))?;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let (pdf, layout) = line.split_once('\t').context("a line needs two paths")?;
        let report: Value = serde_json::from_slice(&std::fs::read(layout)?)?;
        let pages: Vec<PageInput> = serde_json::from_value(report["pages"].clone())?;
        let name = Path::new(pdf)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        for (page, words) in parse::face_traits(&pdfium, Path::new(pdf), &pages)?
            .iter()
            .enumerate()
        {
            let words: Vec<Value> = words
                .iter()
                .map(|(at, bold, italic, traits)| {
                    let word = &pages[page].words[*at];
                    json!([
                        word.text,
                        word.bbox.x,
                        word.bbox.y,
                        word.bbox.w,
                        word.bbox.h,
                        bold,
                        italic,
                        traits.as_slice()
                    ])
                })
                .collect();
            println!("{}", json!({"name": name, "page": page, "words": words}));
        }
    }
    Ok(())
}
