use librarian_core::layout::{self, DocumentInput, Rect};
use std::cell::RefCell;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: evidence headings LAYOUT_JSON...
       evidence first|second|sides|joints OUTPUT LIST [LIKELY]
       evidence plans OUTPUT TABLES";

type Listed = (PathBuf, Vec<(u32, [f32; 4])>);

fn create(output: &str, suffix: &str) -> BufWriter<File> {
    BufWriter::new(File::create(format!("{output}.{suffix}")).expect("writable output"))
}

fn put(file: &mut impl Write, values: &[f32]) {
    for value in values {
        file.write_all(&value.to_le_bytes())
            .expect("writable output");
    }
}

fn say(file: &mut impl Write, line: impl std::fmt::Display) {
    writeln!(file, "{line}").expect("writable output");
}

fn load(path: &Path) -> DocumentInput {
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("layout file can be read"))
            .expect("layout file is JSON");
    serde_json::from_value(serde_json::json!({
        "format": report["document"]["format"],
        "pages": report["pages"],
        "fonts": report["fonts"],
        "outline": report["outline"],
    }))
    .expect("layout file was written with --words")
}

fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.trim_end_matches(".layout.json").to_owned()
}

fn spot(b: &Rect) -> String {
    format!("{:.2}\t{:.2}\t{:.2}\t{:.2}", b.x, b.y, b.w, b.h)
}

fn headings(paths: impl Iterator<Item = String>) {
    let mut output = BufWriter::new(std::io::stdout().lock());
    for path in paths.map(PathBuf::from) {
        let stem = stem(&path);
        layout::observe(&load(&path), |element, traits| {
            let row = serde_json::json!({
                "file": stem,
                "page": element.page,
                "bbox": element.bbox,
                "role": element.role,
                "origin": element.origin,
                "text": element.text.chars().take(120).collect::<String>(),
                "traits": traits.to_vec(),
            });
            say(&mut output, row);
        });
    }
}

fn pieces(mode: &str, output: &str, list: &str, verdicts: Option<String>) {
    let verdicts: Option<Vec<f32>> = verdicts.map(|path| {
        std::fs::read(path)
            .expect("the verdicts can be read")
            .as_chunks()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect()
    });
    let files = RefCell::new((create(output, "f32"), create(output, "places")));
    let row = |place: &str, values: &[f32]| {
        let (matrix, places) = &mut *files.borrow_mut();
        put(matrix, values);
        say(places, place);
    };
    let mut at = 0;
    for path in list.lines().map(PathBuf::from) {
        let stem = stem(&path);
        layout::survey(
            &load(&path),
            |survey| {
                let count = survey.first.len();
                let own = verdicts.as_ref().map(|all| all[at..at + count].to_vec());
                at += count;
                if mode == "joints" || mode == "sides" {
                    return own.or_else(|| Some(survey.sheet.likely(&survey.first)));
                }
                let second = (mode == "second").then(|| {
                    let own = own.as_ref().expect(USAGE);
                    survey.sheet.second(&survey.first, own)
                });
                for (index, piece) in survey.sheet.pieces.iter().enumerate() {
                    let place = format!(
                        "{stem}\t{}\t{}\t{}",
                        survey.page,
                        piece.line,
                        spot(&piece.bbox)
                    );
                    match &second {
                        Some(rows) => row(&place, &rows[index]),
                        None => row(&place, &survey.first[index]),
                    }
                }
                None
            },
            |page, side| {
                if mode == "sides" {
                    let place = format!(
                        "{stem}\t{page}\t{}\t{}",
                        spot(&side.left),
                        spot(&side.right)
                    );
                    row(&place, &side.traits);
                }
                true
            },
            |page, joint| {
                if mode == "sides" {
                    return true;
                }
                let place = format!(
                    "{stem}\t{page}\t{}\t{}",
                    spot(&joint.above),
                    spot(&joint.below)
                );
                row(&place, &joint.traits);
                joint.traits[0] < 3.0 && joint.traits[5] < 0.25
            },
            |_, _| {},
        );
    }
}

fn plans(output: &str, tables: &str) {
    let tables: Vec<Listed> =
        serde_json::from_str(tables).expect("the list names layout files and boxes");
    let (mut ditches, mut spots) = (create(output, "ditches"), create(output, "spots"));
    let (mut seams, mut crowns) = (create(output, "seams"), create(output, "crowns"));
    let mut places = create(output, "places");
    for (path, boxes) in tables {
        let boxes: Vec<(u32, Rect)> = boxes
            .iter()
            .map(|(page, b)| (*page, Rect::from_edges(b[0], b[1], b[2], b[3])))
            .collect();
        layout::plans(
            &load(&path),
            &boxes,
            |at, from, to, traits| {
                put(&mut ditches, traits);
                say(&mut spots, serde_json::json!([path, at, from, to]));
                None
            },
            |at, plan, joins, tops| {
                joins.iter().for_each(|traits| put(&mut seams, traits));
                tops.iter().for_each(|traits| put(&mut crowns, traits));
                let courses: Vec<_> = plan
                    .courses
                    .iter()
                    .map(|course| {
                        let parts: Vec<_> = course
                            .parts
                            .iter()
                            .map(|p| (p.from, p.to, p.bbox.x, p.bbox.right()))
                            .collect();
                        (course.bbox.y, course.bbox.bottom(), parts)
                    })
                    .collect();
                let place = serde_json::json!({
                    "file": path,
                    "table": at,
                    "tracks": plan.tracks,
                    "courses": courses,
                });
                say(&mut places, place);
            },
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().expect(USAGE);
    if mode == "headings" {
        return headings(args);
    }
    let output = args.next().expect(USAGE);
    let list = std::fs::read_to_string(args.next().expect(USAGE)).expect("the list can be read");
    match mode.as_str() {
        "plans" => plans(&output, &list),
        "first" | "second" | "sides" | "joints" => pieces(&mode, &output, &list, args.next()),
        _ => panic!("{USAGE}"),
    }
}
