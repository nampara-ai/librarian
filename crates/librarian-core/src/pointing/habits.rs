//! What the whole of a document says about the way it writes: its decimal mark,
//! and whether the day or the month comes first.
use super::{
    letter::{CODES, SIGNS},
    post,
    sheet::Sheet,
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, Default)]
pub struct Habits {
    /// The comma is the decimal mark.
    pub comma: bool,
    pub day_first: bool,
    /// Something on the paper says which of day and month comes first.
    pub told: bool,
}

/// Whether the words of a cell are the groups of one number: 25 649.63. A cell of a
/// file without positions says no more than its words.
pub fn grouped(words: &[&str]) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let [head, middle @ .., last] = words else {
        return false;
    };
    let head = head.trim_start_matches(|c: char| !c.is_ascii_digit());
    let last = last.trim_end_matches([')', '-']);
    let whole = match last.split_once(['.', ',']) {
        Some((whole, cents)) if digits(cents) && cents.len() <= 2 => whole,
        Some(_) => return false,
        None => last,
    };
    let group = |s: &str| s.len() == 3 && digits(s);
    digits(head)
        && head.len() <= 3
        && !head.starts_with('0')
        && middle.iter().all(|w| group(w))
        && group(whole)
}

pub fn of(sheets: &[Sheet], sizes: &[(f32, f32)]) -> Habits {
    let (mut comma, mut dot, mut day, mut month) = (0u32, 0u32, 0u32, 0u32);
    for sheet in sheets {
        for word in &sheet.words {
            let w = word.text.trim_matches(|c: char| !c.is_ascii_digit());
            let tail = w.bytes().rev().take(3).collect::<Vec<u8>>();
            if let [a, b, mark] = tail[..]
                && w.len() >= 4
                && a.is_ascii_digit()
                && b.is_ascii_digit()
            {
                match mark {
                    b',' => comma += 1,
                    b'.' if w.rfind(',') < w.rfind('.') => dot += 1,
                    _ => {}
                }
            }
            let parts: Vec<&str> = w.split(['/', '.', '-']).collect();
            if let [a, b, c] = parts[..]
                && c.len() >= 2
                && a.len() <= 2
                && let (Ok(x), Ok(y)) = (a.parse::<u32>(), b.parse::<u32>())
            {
                day += u32::from(x > 12 && x <= 31 && y <= 12);
                month += u32::from(y > 12 && y <= 31 && x <= 12);
                // Dotted dates are written day first.
                day += u32::from(w.contains('.') && x <= 31 && y <= 12);
            }
        }
    }
    let abroad = if day == month {
        abroad(sheets, sizes)
    } else {
        0
    };
    Habits {
        comma: comma > dot,
        day_first: day > month || abroad > 0,
        told: day != month || abroad != 0,
    }
}

/// The United States write the month first and nearly everybody else the day. Each
/// kind of evidence counts once: above zero the paper comes from elsewhere.
fn abroad(sheets: &[Sheet], sizes: &[(f32, f32)]) -> i32 {
    /// Taxes, forms of companies and words of a caption.
    const ELSEWHERE: &[&str] = &[
        "vat", "gst", "mwst", "ust", "tva", "iva", "btw", "moms", "ltd", "gmbh", "pty", "plc",
        "sarl", "bv", "ltda", "datum", "fecha", "rechnung", "facture", "factura", "fattura",
        "factuur", "faktura", "fatura",
    ];
    const HERE: &[&str] = &["irs", "ein", "ssn", "usa", "u.s.", "u.s.a."];
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for sheet in sheets {
        for (i, word) in sheet.words.iter().enumerate() {
            let w = word.text.trim_matches(|c: char| {
                !c.is_alphanumeric() && !matches!(c, '$' | '€' | '£' | '.')
            });
            let low = w.to_lowercase();
            let low = low.as_str();
            let next = sheet.words.get(i + 1).map_or("", |n| n.text.as_str());
            if ELSEWHERE.contains(&low.trim_end_matches('.')) {
                seen.insert(if matches!(low, "vat" | "gst") {
                    "tax"
                } else {
                    "words"
                });
            }
            if HERE.contains(&low) || low == "united" && next.starts_with("States") {
                seen.insert("here");
            }
            if low == "sales" && next.to_lowercase().starts_with("tax") {
                seen.insert("sales tax");
            }
            let zip = next.trim_matches(|c: char| !c.is_ascii_digit());
            let zip = zip.split('-').next().unwrap_or("");
            if post::abbreviated(w) && zip.len() == 5 && zip.bytes().all(|b| b.is_ascii_digit()) {
                seen.insert("state");
            }
            if w.len() == 3 && CODES.contains(&w) {
                seen.insert(if w == "USD" { "dollar" } else { "money" });
            }
            let sign = SIGNS.iter().find(|(sign, _)| {
                w.strip_prefix(sign).is_some_and(|rest| {
                    let rest = if rest.is_empty() { next } else { rest };
                    rest.starts_with(|c: char| c.is_ascii_digit())
                })
            });
            if let Some((_, code)) = sign {
                seen.insert(if *code == "USD" { "dollar" } else { "money" });
            }
        }
    }
    let near = |a: f32, b: f32| (a - b).abs() < 4.;
    for &(w, h) in sizes {
        let (w, h) = (w.min(h), w.max(h));
        if near(w, 612.) && (near(h, 792.) || near(h, 1008.)) {
            seen.insert("letter");
        } else if near(w, 595.) && near(h, 842.) {
            seen.insert("a4");
        }
    }
    let of = |what: &str, much: i32| if seen.contains(what) { much } else { 0 };
    let elsewhere = of("tax", 2) + of("words", 1) + of("money", 2) + of("a4", 1);
    let here = of("sales tax", 2)
        + of("state", 2)
        + of("here", 2)
        + of("letter", 1)
        + i32::from(seen.contains("dollar") && !seen.contains("money"));
    elsewhere - here
}
