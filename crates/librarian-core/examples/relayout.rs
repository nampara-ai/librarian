use librarian_core::layout::{self, DocumentInput, RenderOptions};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let output = args.next().expect("usage: relayout OUTPUT LAYOUT_JSON...");
    std::fs::create_dir_all(&output).expect("output folder can be created");
    let set = |name: &str| std::env::var_os(name).is_some();
    let mut options = if set("PLAIN") {
        RenderOptions::plain()
    } else {
        RenderOptions::default()
    };
    options.furniture = set("FURNITURE");
    for path in args {
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).expect("layout file can be read"))
                .expect("layout file is JSON");
        let input: DocumentInput = serde_json::from_value(serde_json::json!({
            "format": report["document"]["format"],
            "pages": report["pages"],
            "fonts": report["fonts"],
            "outline": report["outline"],
        }))
        .expect("layout file was written with --words");
        let document = layout::reconstruct(&input);
        assert!(document.stats.accounted(), "{}", path.display());
        let name = path.file_name().unwrap().to_string_lossy();
        let stem = name.trim_end_matches(".layout.json");
        if set("JSON") {
            std::fs::write(
                output.join(format!("{stem}.json")),
                serde_json::to_vec(&document).expect("document is serializable"),
            )
            .expect("JSON can be written");
        }
        if set("LAYOUT") {
            std::fs::write(
                output.join(format!("{stem}.layout.json")),
                serde_json::to_vec(&serde_json::json!({ "document": document }))
                    .expect("document is serializable"),
            )
            .expect("layout file can be written");
        }
        std::fs::write(
            output.join(format!("{stem}.md")),
            layout::markdown(&document, options),
        )
        .expect("Markdown can be written");
    }
}
