//! Re-project an unedited block map locally without rerunning a PDF or OCR
//! engine. An output directory must be new. No reads outside the map file.
use librarian_core::{
    layout::{self, Role},
    studio::{self, Edition, SourceMap},
};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: projection <blocks.json> <new-directory>".into());
    }
    let old: SourceMap = serde_json::from_slice(&fs::read(&args[0])?)?;
    let out = PathBuf::from(&args[1]);
    fs::create_dir(&out)?;
    let document = layout::reconstruct(&old.input);
    let map = studio::project(old.source, old.input, document);
    let mut uncovered = 0usize;
    let mut reused = 0usize;
    for page in &map.input.pages {
        let mut occurrences = vec![0u32; page.words.len()];
        for b in map
            .blocks
            .iter()
            .filter(|b| b.element.page == page.number && b.visible())
        {
            for &i in &b.element.words {
                occurrences[i as usize] += 1;
            }
        }
        for (i, n) in occurrences.iter().enumerate() {
            if page.words[i].excluded.is_none() {
                uncovered += usize::from(*n == 0);
                reused += usize::from(*n > 1);
            }
        }
    }
    let mut roles = std::collections::BTreeMap::<String, usize>::new();
    for b in map.blocks.iter().filter(|b| b.visible()) {
        *roles.entry(format!("{:?}", b.element.role)).or_default() += 1;
    }
    let headings: Vec<_> = map
        .blocks
        .iter()
        .filter(|b| b.visible() && b.element.role == Role::Heading && b.element.level == Some(1))
        .map(|b| (b.element.page, b.element.text.as_str()))
        .take(16)
        .collect();
    println!(
        "Flow {roles:?}, outside flow {uncovered}, reused {reused}. Heading sample {headings:?}"
    );
    let tasks = studio::clean::plan(&map);
    println!(
        "Questions {}, review only {}, conflicts {}, unaligned {}",
        tasks.questions.len(),
        tasks.questions.iter().filter(|q| q.review).count(),
        tasks.conflicts,
        tasks.unaligned
    );
    fs::write(out.join("questions.json"), serde_json::to_vec(&tasks)?)?;
    fs::write(out.join("blocks.json"), serde_json::to_vec(&map)?)?;
    fs::write(
        out.join("text.md"),
        studio::text_markdown(&map, Edition::Reading, |_| true),
    )?;
    fs::write(
        out.join("edition.md"),
        studio::markdown(&map, Edition::Reading, |_| None),
    )?;
    Ok(())
}
