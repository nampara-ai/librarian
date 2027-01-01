//! Visible source marks shared by prose, table cells and verbatim code.
use super::{Element, escape_html};

pub(crate) const ITALIC: u8 = 1;
pub(crate) const BOLD: u8 = 2;
pub(crate) const CODE: u8 = 4;
pub(crate) const SUP: u8 = 8;
pub(crate) const STRUCK: u8 = 16;
pub(crate) const UNDERLINE: u8 = 32;
pub(crate) const HIGHLIGHT: u8 = 64;
const FACES: [u8; 7] = [ITALIC, BOLD, CODE, SUP, STRUCK, UNDERLINE, HIGHLIGHT];

pub(crate) fn mark_style(span: &crate::layout::Span) -> u8 {
    (u8::from(span.strikeout) * STRUCK)
        | (u8::from(span.underline) * UNDERLINE)
        | (u8::from(span.highlight) * HIGHLIGHT)
}

pub(crate) fn open_marks(out: &mut String, style: u8) {
    // Fixed markup describes the visible marks. A line through text
    // says nothing about who drew it or which revision was accepted.
    if style & HIGHLIGHT != 0 {
        out.push_str("<mark>");
    }
    if style & UNDERLINE != 0 {
        out.push_str("<u>");
    }
    if style & STRUCK != 0 {
        out.push_str("<s>");
    }
}

pub(crate) fn close_marks(out: &mut String, style: u8) {
    if style & STRUCK != 0 {
        out.push_str("</s>");
    }
    if style & UNDERLINE != 0 {
        out.push_str("</u>");
    }
    if style & HIGHLIGHT != 0 {
        out.push_str("</mark>");
    }
}

// Emit the exact byte intervals between events. Prose trims them, code
// must retain every byte including indentation and empty lines.
pub(crate) fn segments(
    len: usize,
    mut events: Vec<(usize, u8, bool)>,
    base: u8,
) -> impl Iterator<Item = (usize, usize, u8)> {
    events.push((len, 0, false));
    events.sort_unstable();
    let mut active = [0usize; FACES.len()];
    let mut start = 0;
    events.into_iter().map(move |(end, mask, open)| {
        let mut style = base;
        for (count, bit) in active.iter_mut().zip(FACES) {
            if *count != 0 {
                style |= bit;
            }
            if mask & bit != 0 {
                if open {
                    *count += 1;
                } else {
                    *count -= 1;
                }
            }
        }
        let from = start;
        start = end;
        (from, end, style)
    })
}

pub(crate) fn mark_events(text: &str, spans: &[crate::layout::Span]) -> Vec<(usize, u8, bool)> {
    let mut events = Vec::new();
    for span in spans {
        let mask = mark_style(span);
        let (a, b) = (span.start as usize, span.end as usize);
        if mask != 0 && a < b && text.get(a..b).is_some() {
            events.push((a, mask, true));
            events.push((b, mask, false));
        }
    }
    events
}

// A fenced code block would show the literal tags or lose a printed
// cancellation. Only our fixed tags are markup. Never activate PDF links.
pub(super) fn marked_code(e: &Element) -> Option<String> {
    let events = mark_events(&e.text, &e.spans);
    if events.is_empty() {
        return None;
    }
    let mut out = String::from("<pre><code>");
    for (from, to, style) in segments(e.text.len(), events, 0) {
        if from < to {
            open_marks(&mut out, style);
            out.push_str(&escape_html(&e.text[from..to]));
            close_marks(&mut out, style);
        }
    }
    out.push_str("</code></pre>");
    Some(out)
}
