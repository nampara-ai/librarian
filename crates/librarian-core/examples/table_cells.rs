//! The tables that the parser finds, for comparison with labelled pages.
//!
//! cargo run --release -p librarian-core --example table_cells < pages.jsonl > cells.jsonl
//!
//! Each input line holds `name` and `input`, as for `tag_labels`. Structure
//! tags are removed first, because they are what the result is compared with.
//! Each output line is one page. A cell is its row, the row after its last,
//! its column, the column after its last, 1 in a header, and its words.
use librarian_core::layout::{self, DocumentInput, Role};
use std::io::{BufRead, Write};

#[derive(serde::Deserialize)]
struct Line {
    name: String,
    input: DocumentInput,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let Line { name, mut input } = serde_json::from_str(&line?)?;
        for page in &mut input.pages {
            page.tags.clear();
            for word in &mut page.words {
                word.tag = None;
            }
        }
        let document = layout::reconstruct(&input);
        assert!(document.stats.accounted(), "{name}");
        for (index, page) in input.pages.iter().enumerate() {
            let tables: Vec<_> = document
                .elements
                .iter()
                .filter(|e| e.page == page.number && e.role == Role::Table)
                .map(|e| {
                    let cells: Vec<_> = e
                        .cells
                        .iter()
                        .map(|c| {
                            serde_json::json!([
                                c.row,
                                c.row + c.rowspan,
                                c.col,
                                c.col + c.colspan,
                                u8::from(c.header),
                                c.words,
                            ])
                        })
                        .collect();
                    serde_json::json!({ "evidence": e.evidence, "cells": cells })
                })
                .collect();
            serde_json::to_writer(
                &mut out,
                &serde_json::json!({ "name": name, "page": index, "tables": tables }),
            )?;
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}
