//! A PDF may draw a deletion with many en dashes over individual letters.
//! Keep those glyphs and their byte offsets in the source layout. Only
//! project them away in a reading copy whose marked ranges are intact.

use super::{Cell, Element, Span};
use std::collections::BTreeMap;

pub(super) fn overprinted(text: &str) -> bool {
    let mut strokes = 0;
    let mut letters = 0;
    for c in text.chars() {
        match c {
            '–' => strokes += 1,
            ' ' => {}
            '/' => letters += 1,
            c if c.is_alphabetic() => letters += 1,
            _ => return false,
        }
    }
    strokes >= 3 && strokes == letters
}

pub(super) fn table_text(cells: &[Cell]) -> String {
    let mut rows: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    for cell in cells {
        rows.entry(cell.row).or_default().push(&cell.text);
    }
    rows.values()
        .map(|row| row.join(" | "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn project(text: &mut String, spans: &mut [Span]) -> bool {
    if !spans.iter().any(|span| span.overprint) {
        return false;
    }
    // Do not modify any range until all of them can be rebased together.
    let mut end = 0;
    for s in spans.iter() {
        let Some(part) = text.get(s.start as usize..s.end as usize) else {
            return false;
        };
        if s.start < end
            || (s.overprint
                && (!s.strikeout
                    || s.code
                    || s.link.is_some()
                    || s.superscript
                    || s.subscript
                    || !overprinted(part)))
        {
            return false;
        }
        end = s.end;
    }
    let mut copy = String::with_capacity(text.len());
    let mut at = 0;
    for s in spans {
        let (start, end) = (s.start as usize, s.end as usize);
        copy.push_str(&text[at..start]);
        s.start = copy.len() as u32;
        let part = &text[start..end];
        if s.overprint {
            copy.extend(part.chars().filter(|c| *c != '–'));
            s.overprint = false;
        } else {
            copy.push_str(part);
        }
        s.end = copy.len() as u32;
        at = end;
    }
    copy.push_str(&text[at..]);
    *text = copy;
    true
}

impl Element {
    pub(super) fn has_overprint(&self) -> bool {
        self.spans.iter().any(|s| s.overprint)
            || self
                .cells
                .iter()
                .any(|c| c.spans.iter().any(|s| s.overprint))
    }

    pub(crate) fn project_overprints(&mut self) {
        if self.cells.is_empty() {
            project(&mut self.text, &mut self.spans);
        } else if self.spans.is_empty() {
            let mut changed = false;
            for cell in &mut self.cells {
                changed |= project(&mut cell.text, &mut cell.spans);
            }
            if changed {
                self.text = table_text(&self.cells);
            }
        }
    }
}
