//! Earlier states of a PDF that are still inside the file.
//!
//! A program can save changes by adding them at the end. What stood on a page
//! before is then no longer shown, but it is still in the file. Each earlier
//! end of the file is opened, and the words of its pages are compared with
//! those of today.

use librarian_core::layout::{Differs, Earlier};
use pdfium_render::prelude::*;
use std::collections::HashMap;

/// States that are compared, counted from the present one back.
const STATES: usize = 3;
/// Pages that are compared, over all states.
const PAGES: usize = 3_000;
const WORDS: usize = 200;

/// Where the file ended before something was added.
fn ends(data: &[u8]) -> Vec<usize> {
    let mut ends: Vec<usize> = data
        .windows(5)
        .enumerate()
        .filter(|(_, word)| *word == b"%%EOF")
        .map(|(at, _)| at + 5)
        .collect();
    // The first part of a file made for the web ends in the same way.
    let web = &data[..data.len().min(2048)];
    if ends.len() > 1 && web.windows(11).any(|word| word == b"/Linearized") {
        ends.remove(0);
    }
    ends.retain(|end| data.len() - end > 64);
    ends
}

/// Words of `a` that `b` does not have, in their order.
fn missing(a: &[String], b: &[String]) -> (String, usize) {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for word in b {
        *count.entry(word).or_default() += 1;
    }
    let mut left: Vec<&str> = Vec::new();
    for word in a {
        match count.get_mut(word.as_str()) {
            Some(more) if *more > 0 => *more -= 1,
            _ => left.push(word),
        }
    }
    let shown = &left[..left.len().min(WORDS)];
    (shown.join(" "), left.len())
}

/// The words of a page, with those in form fields and notes.
fn words(pdf: &PdfDocument<'_>, index: i32) -> Vec<String> {
    let Ok(mut page) = pdf.pages().get(index) else {
        return Vec::new();
    };
    // The document was opened for this comparison only.
    let _ = page.flatten();
    let text = page.text().map(|text| text.all()).unwrap_or_default();
    text.split_whitespace().map(str::to_owned).collect()
}

/// The states whose text differs from that of today, the latest first.
pub(super) fn states(pdfium: &Pdfium, mut file: &std::fs::File) -> Vec<Earlier> {
    use std::io::{Read, Seek};
    let mut data = Vec::new();
    if file.rewind().is_err() || file.read_to_end(&mut data).is_err() {
        return Vec::new();
    }
    let ends = ends(&data);
    if ends.is_empty() {
        return Vec::new();
    }
    let Ok(now) = pdfium.load_pdf_from_byte_slice(&data, None) else {
        return Vec::new();
    };
    let count = now.pages().len();
    let mut today: HashMap<i32, Vec<String>> = HashMap::new();
    let mut left = PAGES;
    let mut found: Vec<Earlier> = Vec::new();
    for end in ends.into_iter().rev().take(STATES) {
        let Ok(state) = pdfium.load_pdf_from_byte_slice(&data[..end], None) else {
            continue;
        };
        let pages = state.pages().len();
        let mut changed = Vec::new();
        for index in 0..pages.max(count).min(left as i32) {
            left -= 1;
            let then = words(&state, index);
            let now = today.entry(index).or_insert_with(|| words(&now, index));
            let (removed, removed_words) = missing(&then, now);
            let (added, added_words) = missing(now, &then);
            if removed_words + added_words > 0 {
                changed.push(Differs {
                    page: index as u32 + 1,
                    removed,
                    removed_words: removed_words as u32,
                    added,
                    added_words: added_words as u32,
                });
            }
        }
        if !changed.is_empty() && found.last().is_none_or(|last| last.changed != changed) {
            found.push(Earlier {
                bytes: end as u64,
                pages: pages as u32,
                changed,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_ends_where_more_was_added_and_moved_words_are_no_change() {
        let body = "x".repeat(100);
        let file = format!("%PDF-1.4 {body}%%EOF\n{body}%%EOF\n");
        assert_eq!(ends(file.as_bytes()), [114]);
        let web = format!("%PDF-1.4 /Linearized {body}%%EOF\n{body}%%EOF\n{body}%%EOF\n");
        assert_eq!(ends(web.as_bytes()).len(), 1);
        let list = |text: &str| -> Vec<String> { text.split(' ').map(str::to_owned).collect() };
        let then = list("Special discount valid until 31.12. see price list");
        let now = list("see price list Special discount upon request");
        assert_eq!(missing(&then, &now), ("valid until 31.12.".into(), 3));
        assert_eq!(missing(&now, &then), ("upon request".into(), 2));
    }
}
