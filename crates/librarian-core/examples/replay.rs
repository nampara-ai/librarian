//! Replay recorded editor rounds through the current harness, without a model.
//!
//! The fast pipeline records every command a model sent, round by round, in
//! the table `editor_sections` of the workspace database. This program reads
//! those rounds as JSON on standard input, applies them to each section's
//! original pad with the harness as it now is, and prints the resulting
//! Markdown. A change to how commands are applied can so be measured on real
//! replies at no cost. Input: a JSON array with one object per section, each
//! holding `lines` (the section's original pad lines), `steps` (the recorded
//! rounds, each with `outcomes`, each with `op`) and `next_id` (the first
//! number free for new lines).
//!
//!     cargo run --release -p librarian-core --example replay < rounds.json
use librarian_core::editor::{self, Line, Op};
use std::io::Read;

#[derive(serde::Deserialize)]
struct Outcome {
    op: Op,
}

#[derive(serde::Deserialize)]
struct Step {
    outcomes: Vec<Outcome>,
}

#[derive(serde::Deserialize)]
struct Section {
    lines: Vec<Line>,
    steps: Vec<Step>,
    next_id: u32,
}

fn main() {
    let mut raw = String::new();
    std::io::stdin()
        .read_to_string(&mut raw)
        .expect("standard input is readable");
    let sections: Vec<Section> =
        serde_json::from_str(&raw).expect("input is the JSON described above");
    let mut out = Vec::new();
    for section in sections {
        let original = section.lines.clone();
        let mut lines = section.lines;
        let mut allowed: Vec<u32> = lines.iter().map(|l| l.id).collect();
        let mut next = section.next_id;
        for step in section.steps {
            let ops: Vec<Op> = step.outcomes.into_iter().map(|o| o.op).collect();
            editor::apply(&mut lines, &original, &mut allowed, &mut next, &ops);
        }
        out.push(editor::render(&lines));
    }
    print!("{}", out.join("\n\n"));
}
