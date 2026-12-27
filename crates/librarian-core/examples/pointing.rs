//! Fill schemas from parse layouts without the rest of the program. Reads lines
//! of three tab-separated paths from standard input: layout, schema, output.
//! usage: pointing [CERTAIN] [WEIGHTS|-] [claims]
//! CERTAIN is the confidence below which a value is withheld; WEIGHTS a JSON
//! list of numbers; `claims` also writes every candidate with its features.
use librarian_core::pointing::{CERTAIN, FEATURES, Weights, extract, read_shape, unsourced};
use std::{collections::BTreeMap, io::BufRead, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let certain = args
        .first()
        .map_or(CERTAIN, |a| a.parse().expect("a number"));
    let weights = match args.get(1).filter(|a| *a != "-") {
        Some(path) => {
            let list: Vec<f32> = serde_json::from_slice(&std::fs::read(path).expect("weights"))
                .expect("a list of numbers");
            Weights(<[f32; FEATURES]>::try_from(list).expect("one weight for every feature"))
        }
        None => Weights::default(),
    };
    let claims = args.get(2).is_some_and(|a| a == "claims");
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("a line");
        let [layout, schema, output] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("three paths expected")
        };
        let bytes = std::fs::read(layout).expect("a layout");
        let shape = read_shape(&std::fs::read_to_string(schema).expect("a schema"))
            .expect("a usable schema");
        let start = Instant::now();
        let report = extract(&bytes, &shape, &weights, certain, claims).expect("a report");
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
        let body = serde_json::json!({"data": report.data, "ms": ms, "missing_source": unsourced(&report, &words), "fields": report.fields, "claims": report.claims});
        std::fs::write(output, body.to_string()).expect("an output");
    }
}
