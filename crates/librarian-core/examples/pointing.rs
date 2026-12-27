//! Fill schemas from parse layouts without the rest of the program. Reads lines
//! of three tab-separated paths from standard input: layout, schema, output.
use librarian_core::pointing::{CERTAIN, Weights, extract, read_shape, unsourced};
use std::{collections::BTreeMap, io::BufRead, time::Instant};

fn main() {
    // Confidence below which a value is withheld; 0 gives everything.
    let certain = std::env::args()
        .nth(1)
        .map_or(CERTAIN, |a| a.parse().expect("a number"));
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("a line");
        let [layout, schema, output] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("three paths expected")
        };
        let bytes = std::fs::read(layout).expect("a layout");
        let shape = read_shape(&std::fs::read_to_string(schema).expect("a schema"))
            .expect("a usable schema");
        let start = Instant::now();
        let report = extract(&bytes, &shape, &Weights::default(), certain).expect("a report");
        let ms = start.elapsed().as_secs_f64() * 1000.;
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
        let words: BTreeMap<u32, Vec<String>> = parsed["pages"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                let words = p["words"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|w| w["text"].as_str().unwrap_or("").to_owned())
                    .collect();
                (p["number"].as_u64().unwrap_or(0) as u32, words)
            })
            .collect();
        let body = serde_json::json!({"data": report.data, "ms": ms, "missing_source": unsourced(&report, &words), "fields": report.fields});
        std::fs::write(output, body.to_string()).expect("an output");
    }
}
