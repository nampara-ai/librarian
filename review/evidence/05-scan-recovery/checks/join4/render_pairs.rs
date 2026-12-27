use librarian_core::layout;
/// Render immutable layout records in both rich and visible-label modes.
/// The optional reconstruction diagnostic reruns layout on the input words.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use layout::{DocumentInput, RenderOptions};
    use std::{fs, path::PathBuf};
    #[derive(serde::Deserialize)]
    struct Artifact {
        document: layout::Document,
        markdown_blake3: String,
    }
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or("input directory required")?);
    let output = PathBuf::from(args.next().ok_or("fresh output directory required")?);
    let mut options = RenderOptions::default();
    let (mut rebuild, mut verify, mut plain) = (false, false, false);
    for a in args {
        match a.as_str() {
            "--furniture" => options.furniture = true,
            "--reading-edition" => options.reading_edition = true,
            "--page-markers" => options.page_markers = true,
            "--plain" => plain = true,
            "--verify" => verify = true,
            "--rebuild" => rebuild = true,
            _ => return Err(format!("Unknown flag {a}").into()),
        }
    }
    if plain {
        options.styles = false;
        options.pictures = false;
    }
    let mut files = Vec::new();
    for path in fs::read_dir(&input)? {
        let e = path?;
        if let Some(k) = e.file_name().to_string_lossy().strip_suffix(".layout.json") {
            files.push((k.to_string(), e.path()));
        }
    }
    files.sort_unstable();
    if files.is_empty() {
        return Err("No layout files".into());
    }
    fs::create_dir(&output)?;
    let count = files.len();
    let (mut rich_hits, mut label_hits, mut changed, mut neither, mut mismatch) = (0, 0, 0, 0, 0);
    let dirs = if rebuild {
        vec!["rich", "labels", "rebuilt-rich", "rebuilt-labels"]
    } else {
        vec!["rich", "labels"]
    };
    for dir in &dirs {
        fs::create_dir(output.join(dir))?;
    }
    for (k, p) in files {
        let bytes = fs::read(p)?;
        let src: Artifact = serde_json::from_slice(&bytes)?;
        let render = |d: &layout::Document, l: bool| {
            layout::markdown(
                d,
                RenderOptions {
                    link_labels: l,
                    ..options
                },
            )
        };
        let name = format!("{k}.md");
        let rich = render(&src.document, false);
        let labels = render(&src.document, true);
        let matches = |s: &str| blake3::hash(s.as_bytes()).to_hex().as_str() == src.markdown_blake3;
        let (a, b) = (matches(&rich), matches(&labels));
        rich_hits += a as usize;
        label_hits += b as usize;
        neither += (!a && !b) as usize;
        changed += (rich != labels) as usize;
        if verify && !matches(&fs::read_to_string(input.join(&name))?) {
            mismatch += 1
        }
        fs::write(output.join("rich").join(&name), &rich)?;
        fs::write(output.join("labels").join(&name), &labels)?;
        if rebuild {
            let mut src_input: serde_json::Value = serde_json::from_slice(&bytes)?;
            src_input["format"] = serde_json::Value::String(src.document.format.clone());
            let doc: DocumentInput = serde_json::from_value(src_input)?;
            let d = layout::reconstruct(&doc);
            fs::write(output.join("rebuilt-rich").join(&name), render(&d, false))?;
            fs::write(output.join("rebuilt-labels").join(name), render(&d, true))?;
        }
    }
    let totals = serde_json::json!({"count":count,"options":options,"changed":changed,"rich_hash_matches":rich_hits,"label_hash_matches":label_hits,"neither_matches":neither,"verify_input_files":verify,"source_md_mismatch":mismatch,"rebuilt":rebuild});
    fs::write(
        output.join("summary.json"),
        serde_json::to_string_pretty(&totals)?,
    )?;
    println!("{totals}");
    if verify && (mismatch > 0 || neither > 0) {
        return Err("Source digest or reconstruction mismatch".into());
    }
    Ok(())
}
