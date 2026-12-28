use librarian_core::layout;
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};
fn main() {
    let mut args = env::args().skip(1);
    let dest = PathBuf::from(args.next().unwrap());
    fs::create_dir_all(&dest).unwrap();
    for path in args {
        let path = PathBuf::from(path);
        let mut r: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let format = r["document"]["format"].take();
        r.as_object_mut().unwrap().remove("document");
        r["format"] = format;
        let input: layout::DocumentInput = serde_json::from_value(r).unwrap();
        let doc = layout::reconstruct(&input);
        let stem = path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .strip_suffix(".layout.json")
            .unwrap();
        let md = layout::markdown(
            &doc,
            layout::RenderOptions {
                furniture: true,
                page_markers: true,
                ..Default::default()
            },
        );
        fs::write(dest.join(format!("{stem}.md")), md).unwrap();
        let mut output = json!({"document":doc});
        if input.pages.len() == 1 {
            output["pages"] = json!(input.pages);
        }
        fs::write(
            dest.join(path.file_name().unwrap()),
            serde_json::to_vec(&output).unwrap(),
        )
        .unwrap();
    }
}
