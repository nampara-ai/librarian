//! Labels for training the table reader, from the structure tags of PDFs.
//!
//! cargo run --release -p librarian-core --example tag_labels < pages.jsonl > labels.jsonl
//!
//! Each input line holds `name` and `input`, as the parser records a file.
//! Each output line is one page with tagged tables. A label is a word index,
//! the number of the table, the first row and the row after the last, the
//! first column and the column after the last, and 1 in a header row. The
//! words of a tagged table that the parser refused are listed as unknown.
use librarian_core::layout::{DocumentInput, tags};
use std::io::{BufRead, Write};

#[derive(serde::Deserialize)]
struct Line {
    name: String,
    input: DocumentInput,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let Line { name, input } = serde_json::from_str(&line?)?;
        for (index, page) in input.pages.iter().enumerate() {
            let mut known = vec![false; page.words.len()];
            let mut labels = Vec::new();
            for (number, region) in tags::tables(page).into_iter().enumerate() {
                for cell in region.table.into_iter().flat_map(|table| table.cells) {
                    for word in cell.words {
                        known[word as usize] = true;
                        labels.push([
                            word,
                            number as u32,
                            cell.row,
                            cell.row + cell.rowspan,
                            cell.col,
                            cell.col + cell.colspan,
                            cell.header.into(),
                        ]);
                    }
                }
            }
            let unknown: Vec<u32> = (0..page.words.len() as u32)
                .filter(|id| !known[*id as usize] && tags::within(page, *id).is_some())
                .collect();
            if labels.is_empty() && unknown.is_empty() {
                continue;
            }
            serde_json::to_writer(
                &mut out,
                &serde_json::json!({
                    "name": name, "page": index, "labels": labels, "unknown": unknown,
                }),
            )?;
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}
