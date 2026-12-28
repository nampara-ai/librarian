//! Checks that no chart takes a word of a table that the author of a tagged
//! PDF declared. Prints one line for each file with charts and a sum.
//!
//! cargo run --release -p librarian-native --example chart_tables -- \
//!     --pdfium /path/to/libpdfium.so a.pdf b.pdf ...
use anyhow::Result;
use librarian_core::layout;
use librarian_native::parse;
use std::path::{Path, PathBuf};

fn main() -> Result<()> {
    let mut library = None;
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pdfium" => library = args.next().map(PathBuf::from),
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let engine = parse::pdfium(Path::new("."), library.as_deref())?;
    let mut sum = [0usize; 5];
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let input = match parse::pdf_drawing(&engine, &file) {
            Ok(input) => input,
            Err(e) => {
                println!("{name}\tfailed\t{e}");
                sum[4] += 1;
                continue;
            }
        };
        let mut line = String::new();
        for page in &input.pages {
            let tables = layout::tags::tables(page);
            sum[0] += tables.len();
            sum[1] += page.charts.len();
            let mut lost = Vec::new();
            for table in &tables {
                let words = table
                    .table
                    .iter()
                    .flat_map(|t| &t.cells)
                    .flat_map(|c| &c.words);
                let taken = |w: &&u32| page.charts.iter().any(|c| c.words.contains(w));
                let taken: Vec<&str> = words
                    .filter(taken)
                    .map(|w| page.words[*w as usize].text.as_str())
                    .collect();
                if !taken.is_empty() {
                    sum[2] += 1;
                    sum[3] += taken.len();
                    lost.push(taken.join(" "));
                }
            }
            if !page.charts.is_empty() {
                line += &format!(
                    "\tp{} charts {} tables {}",
                    page.number,
                    page.charts.len(),
                    tables.len()
                );
                if !lost.is_empty() {
                    line += &format!(" LOST {lost:?}");
                }
            }
        }
        if !line.is_empty() {
            println!("{name}{line}");
        }
    }
    println!(
        "tables {} charts {} tables that lost words {} words {} files that failed {}",
        sum[0], sum[1], sum[2], sum[3], sum[4]
    );
    Ok(())
}
