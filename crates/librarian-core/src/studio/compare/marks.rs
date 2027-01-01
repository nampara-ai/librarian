//! Compare projected marks only at identical UTF-8 coordinates. A writer
//! can retype a word without changing the letters and remove a strikeout.
use crate::layout::{
    Span,
    render::marks::{mark_events, segments},
};
use std::ops::Range;

// Adjacent or overlapping spans with the same visible effect form
// one run even if the sides used different PDF words or font runs.
fn runs(text: &str, spans: &[Span]) -> impl Iterator<Item = (usize, u8)> {
    let mut pieces = segments(text.len(), mark_events(text, spans), 0)
        .filter(|&(start, end, _)| start < end)
        .peekable();
    std::iter::from_fn(move || {
        let (_, mut end, style) = pieces.next()?;
        while let Some((_, next, _)) = pieces.next_if(|&(_, _, other)| other == style) {
            end = next;
        }
        Some((end, style))
    })
}

pub(super) fn differences<'a>(
    text: &'a str,
    left: &'a [Span],
    right: &'a [Span],
) -> impl Iterator<Item = (Range<usize>, u8, u8)> + 'a {
    let mut a = runs(text, left).peekable();
    let mut b = runs(text, right).peekable();
    let mut from = 0;
    std::iter::from_fn(move || {
        while let (Some(&(x, l)), Some(&(y, r))) = (a.peek(), b.peek()) {
            let end = x.min(y);
            let interval = from..end;
            from = end;
            if end == x {
                a.next();
            }
            if end == y {
                b.next();
            }
            if l != r {
                return Some((interval, l, r));
            }
        }
        None
    })
}
