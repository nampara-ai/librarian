//! The blocks of each page in reading order, for comparison with tagged pages.
//!
//! cargo run --release -p librarian-core --example page_blocks < pages.jsonl > blocks.jsonl
//!
//! Each input line holds `name` and `input`, a document as the parser stores
//! it. Each output line is one page. A block is its role and its words, by
//! their position on the page. `tools/bench/tag_blocks.py` compares them with
//! the structure tags in the input, which have to be hidden from the parser.
use librarian_core::layout::{self, DocumentInput};
use std::io::{BufRead, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let mut line: serde_json::Value = serde_json::from_str(&line?)?;
        let name = line["name"].take();
        for page in line["input"]["pages"].as_array_mut().into_iter().flatten() {
            page["tags"] = serde_json::json!([]);
            for word in page["words"].as_array_mut().into_iter().flatten() {
                word["tag"] = serde_json::Value::Null;
            }
        }
        let input: DocumentInput = serde_json::from_value(line["input"].take())?;
        let document = layout::reconstruct(&input);
        assert!(document.stats.accounted(), "{name}");
        for (index, page) in input.pages.iter().enumerate() {
            let elements = document.elements.iter().filter(|e| e.page == page.number);
            let blocks: Vec<_> = elements
                .map(|e| {
                    let cells = e.cells.iter().flat_map(|cell| &cell.words);
                    let words: Vec<_> = e.words.iter().chain(cells).collect();
                    serde_json::json!([e.role, words])
                })
                .collect();
            let page = serde_json::json!({ "name": name, "page": index, "blocks": blocks });
            serde_json::to_writer(&mut out, &page)?;
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}
