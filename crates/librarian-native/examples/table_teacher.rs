//! Replay an optional one-table transcript on a single-page lab PDF.
//! Reads paths from the command line, emits JSONL to a private scratch file.
//! No models, benchmark labels or test references are accessed here.
use anyhow::{Context, Result, ensure};
use librarian_core::layout::Rect;
use librarian_native::{parse, structure::replay_table_reading};
use serde_json::json;
use std::{env, fs, path::PathBuf};

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let lib = args
        .next()
        .context("provide PDFium, transcript directory or -, and single-page PDFs")?;
    let transcripts = args.next().context("provide transcript directory or -")?;
    let pdfium = parse::pdfium(std::path::Path::new("."), Some(&lib))?;
    for path in args {
        let mut parsed = parse::parse(&pdfium, &path)?;
        ensure!(
            parsed.input.pages.len() == 1 && parsed.document.stats.accounted(),
            "expected one accounted page"
        );
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("expected UTF-8 stem")?;
        let teacher = if transcripts != std::path::Path::new("-") {
            let reply = fs::read_to_string(transcripts.join(format!("{id}.txt")))?;
            let page = &parsed.input.pages[0];
            let crop = Rect::new(0., 0., page.width, page.height);
            replay_table_reading(&mut parsed.input, crop, &reply)?.map(|doc| doc.elements)
        } else {
            None
        };
        println!(
            "{}",
            json!({"id":id, "words": parsed.input.pages[0].words,
            "fast": parsed.document.elements, "teacher": teacher})
        );
    }
    Ok(())
}
