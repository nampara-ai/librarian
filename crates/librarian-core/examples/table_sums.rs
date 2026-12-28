//! The sums of tables, for measurements with `tools/bench/sums.py`.
//!
//! cargo run --release -p librarian-core --example table_sums < tables.jsonl
//!
//! Each input line holds `cells`, a list of cells: the row, the row after its
//! last, the column, the column after its last, 1 in a header, and the text.
//! Each output line is what the parser says about the sums of that table.
use librarian_core::layout::{Cell, Rect, sums::sums};
use std::io::{BufRead, Write};

#[derive(serde::Deserialize)]
struct Table {
    cells: Vec<(u32, u32, u32, u32, u8, String)>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let table: Table = serde_json::from_str(&line?)?;
        let cells = table
            .cells
            .into_iter()
            .map(|(row, below, col, after, header, text)| Cell {
                row,
                col,
                rowspan: below - row,
                colspan: after - col,
                header: header == 1,
                text,
                bbox: Rect::default(),
                words: Vec::new(),
                spans: Vec::new(),
            });
        let found = sums("", &cells.collect::<Vec<_>>());
        writeln!(out, "{}", serde_json::to_string(&found)?)?;
    }
    Ok(())
}
