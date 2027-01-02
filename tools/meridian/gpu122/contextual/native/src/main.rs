#![forbid(unsafe_code)]
use meridian_selector::{Batch, Language, select};
use serde::Serialize;
use std::{
    env,
    error::Error,
    hint::black_box,
    io::{self, Read, Write},
    time::Instant,
};

const HELP: &str = "meridian select INDEX < batch.json > decisions.json
meridian bench INDEX REPETITIONS < batch.json > timings.json
meridian verify INDEX";

#[derive(Serialize)]
struct Measurement<T> {
    load_ns: u128,
    parse_ns: u128,
    first_ns: u128,
    times_ns: Vec<u128>,
    decisions: T,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" {
        println!("{HELP}");
        return Ok(());
    }
    let (path, repeat) = match args.as_slice() {
        [mode, path] if mode == "verify" => {
            Language::open(path)?.verify_all()?;
            println!("All index pages verified");
            return Ok(());
        }
        [mode, path] if mode == "select" => (path, 0),
        [mode, path, n] if mode == "bench" => {
            let reps: usize = n.parse()?;
            if !(1..=100000).contains(&reps) {
                return Err("Expected 1 to 100000 iterations".into());
            }
            (path, reps)
        }
        _ => return Err(HELP.into()),
    };
    let mut raw = Vec::new();
    io::stdin().lock().read_to_end(&mut raw)?;
    let start = Instant::now();
    let batch: Batch = serde_json::from_slice(&raw)?;
    let parse_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let lang = Language::open(path)?;
    let load_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let decisions = select(&batch, &lang)?;
    let first_ns = start.elapsed().as_nanos();
    let mut out = io::BufWriter::new(io::stdout().lock());
    if repeat == 0 {
        serde_json::to_writer(&mut out, &decisions)?;
    } else {
        let mut times_ns = Vec::with_capacity(repeat);
        for _ in 0..repeat {
            let start = Instant::now();
            let answer = black_box(select(black_box(&batch), black_box(&lang))?);
            times_ns.push(start.elapsed().as_nanos());
            if answer != decisions {
                return Err("Inconsistent result".into());
            }
        }
        serde_json::to_writer(
            &mut out,
            &Measurement {
                parse_ns,
                load_ns,
                first_ns,
                times_ns,
                decisions,
            },
        )?;
    }
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}
