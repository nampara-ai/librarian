//! A citation in the PDF is usually ordinary text. Keep the defensive
//! spelling as our fallback, including for readers that join paragraphs.
use std::ops::Range;

// Bound the cost of the extra parse on long scans.
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Brackets {
    // Byte offsets of escape characters, ordered by emission.
    cuts: Vec<usize>,
}

impl Brackets {
    /// Consider only balanced pairs on a single line, away from actual links,
    /// definitions, task markers, code and nested delimiters.
    pub(super) fn observe(&mut self, start: usize, piece: &str) {
        if start >= MAX_BYTES
            || piece.len() > 16_384
            || !piece.contains("\\[")
            || piece.contains(['\n', '\r', '`'])
        {
            return;
        }
        let saved = self.cuts.len();
        let mut open = None;
        let mut bytes = piece.bytes().enumerate();
        while let Some((i, ch)) = bytes.next() {
            if matches!(ch, b'[' | b']') {
                // Includes delimiters supplied by the annotation renderer.
                self.cuts.truncate(saved);
                return;
            }
            if ch != b'\\' {
                continue;
            }
            match bytes.next() {
                Some((_, b'[')) => {
                    if open.replace(i).is_some() {
                        self.cuts.truncate(saved);
                        return;
                    }
                }
                Some((_, b']')) => {
                    let Some(left) = open.take() else { continue };
                    let inner = &piece[left + 2..i];
                    if !inner.trim().is_empty()
                        && !matches!(inner, "x" | "X")
                        && !inner.starts_with(['^', '@'])
                        && !piece[..left].ends_with(['!', '\\', ']'])
                        && !piece[i + 2..].starts_with([':', '(', '['])
                        && !piece[i + 2..].starts_with("\\[")
                    {
                        self.cuts.extend([start + left, start + i]);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn pending(&self) -> bool {
        !self.cuts.is_empty()
    }

    /// A local parse cannot prove that a reference in a different paragraph
    /// stays inert. Require identical events throughout the entire document.
    pub(super) fn finish(&mut self, out: &mut String) {
        if !self.pending() {
            return;
        }
        if out.len() > MAX_BYTES {
            self.cuts.clear();
            return;
        }
        let mut plain = String::with_capacity(out.len() - self.cuts.len());
        let mut from = 0;
        for &at in &self.cuts {
            plain.push_str(&out[from..at]);
            from = at + 1;
        }
        plain.push_str(&out[from..]);
        if super::same_events(out, &plain) {
            *out = plain;
        } else {
            self.cuts.clear();
        }
    }

    pub(super) fn translated(&self, range: Range<usize>) -> Range<usize> {
        let after = |n| n - self.cuts.partition_point(|&i| i < n);
        after(range.start)..after(range.end)
    }
}
