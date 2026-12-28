//! Reads the scenes written by the example `chart_scenes` of `librarian-native`
//! and writes one line of JSON for each page: the charts and their tables.
//!
//! cargo run --release -p librarian-charts --example decompile -- a.json b.json ...
use librarian_charts::{Chart, Scene, charts};
use std::{fmt::Write as _, time::Instant};

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn html(chart: &Chart) -> String {
    let mut out = String::from("<table>\n");
    if let Some(title) = &chart.title {
        let _ = writeln!(out, "<caption>{}</caption>", escape(&title.text));
    }
    for row in chart.table() {
        out.push_str("<tr>");
        for cell in row {
            let tag = if cell.header { "th" } else { "td" };
            let mut spans = String::new();
            if cell.columns > 1 {
                let _ = write!(spans, " colspan=\"{}\"", cell.columns);
            }
            if cell.rows > 1 {
                let _ = write!(spans, " rowspan=\"{}\"", cell.rows);
            }
            let _ = write!(out, "<{tag}{spans}>{}</{tag}>", escape(&cell.text));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n");
    out
}

fn main() {
    for path in std::env::args().skip(1) {
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("{path}: cannot be read");
            continue;
        };
        let scene: Scene = match serde_json::from_slice(&bytes) {
            Ok(scene) => scene,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        #[cfg(feature = "explain")]
        if std::env::var_os("EXPLAIN").is_some() {
            println!("{}", librarian_charts::explain(&scene));
            continue;
        }
        #[cfg(feature = "explain")]
        if std::env::var_os("PROOF").is_some() {
            for (chart, proof) in librarian_charts::proofs(&scene) {
                println!(
                    "{path}\t{:.0?}\t{proof}\t{:?}",
                    chart.frame,
                    chart.title.map(|t| t.text)
                );
            }
            continue;
        }
        let start = Instant::now();
        let found = charts(&scene);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let tables: Vec<String> = found.iter().map(html).collect();
        let line = serde_json::json!({
            "page": path,
            "ms": ms,
            "charts": found,
            "tables": tables,
        });
        println!("{line}");
    }
}
