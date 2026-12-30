use super::{Font, PageInput};

#[derive(Default, Clone, Copy)]
struct Count {
    words: usize,
    chars: usize,
    mono_words: usize,
    mono_chars: usize,
    coded: usize,
}

impl Count {
    fn of(page: &PageInput, fonts: &[Font]) -> Self {
        let mut count = Self::default();
        for word in &page.words {
            if word.excluded.is_some() || word.ocr_typography() {
                continue;
            }
            let chars = word.text.chars().count();
            count.words += 1;
            count.chars += chars;
            if fonts.get(word.font as usize).is_some_and(|f| f.mono) {
                count.mono_words += 1;
                count.mono_chars += chars;
                count.coded += usize::from(coded(&word.text));
            }
        }
        count
    }

    fn plus(self, other: Self) -> Self {
        Self {
            words: self.words + other.words,
            chars: self.chars + other.chars,
            mono_words: self.mono_words + other.mono_words,
            mono_chars: self.mono_chars + other.mono_chars,
            coded: self.coded + other.coded,
        }
    }

    fn prose(self) -> bool {
        self.words >= 30
            && self.mono_chars * 10 >= self.chars * 6
            && self.coded * 25 <= self.mono_words
    }
}

fn coded(text: &str) -> bool {
    text.contains(['{', '}', '=', '<', '>', '\\', '|', '~', '^', '`'])
        || ["()", "::", "->", "//", "--"]
            .iter()
            .any(|s| text.starts_with(s) || text.ends_with(s))
        || text.trim_matches('_').contains('_')
        || (text.starts_with('#') && text[1..].starts_with(char::is_alphabetic))
        || (text.ends_with(';') && text.contains(['(', ')', '"', '\'']))
}

pub(super) fn program_text(text: &str) -> bool {
    text.split_whitespace().any(coded)
        || text.lines().any(|line| {
            let line = line.trim();
            line.starts_with('#')
                || ["$ ", ">>> ", "In [", "Out[", "import ", "return ", "def "]
                    .iter()
                    .any(|prefix| line.starts_with(prefix))
                || line.starts_with("from ") && line.contains(" import ")
                || line.contains(')')
                    && line
                        .split_once('(')
                        .is_some_and(|(name, _)| name.ends_with(char::is_alphanumeric))
                || line.ends_with(['{', '}', ';', ':']) && line.contains(['(', '[', '"', '\''])
        })
}

impl super::Element {
    // Fixed pitch can describe a whole printed label or passage. Keep the
    // typography on the source and distinguish it from code within a sentence.
    pub(crate) fn typewritten_prose(&self) -> bool {
        if self.role != super::Role::Paragraph
            || self.spans.is_empty()
            || !self.spans.iter().all(|s| s.code)
            || self.text.split_whitespace().nth(2).is_none()
            || program_text(&self.text)
        {
            return false;
        }
        let mut end = 0;
        for span in &self.spans {
            if self
                .text
                .get(end..span.start as usize)
                .is_none_or(|s| !s.trim().is_empty())
            {
                return false;
            }
            end = span.end as usize;
        }
        self.text.get(end..).is_some_and(|s| s.trim().is_empty())
    }
}

/// Widely led callout lines can exceed the body paragraph's pitch. Preserve
/// each original text box and link only an aligned run ending in a sentence.
pub(super) fn callouts(elements: &mut [super::Element]) {
    use super::text::{sentence_end, terminal};
    let line = |e: &super::Element| {
        e.typewritten_prose() && !e.text.contains('\n') && e.source_figure.is_none() && !e.continues
    };
    for run in elements.chunk_by_mut(|a, b| {
        let step = (b.bbox.y - a.bbox.y) / a.font_size;
        a.page == b.page
            && (a.font_size - b.font_size).abs() <= 0.25
            && (a.bbox.x - b.bbox.x).abs() <= 0.25 * a.font_size
            && (0.95..=2.0).contains(&step)
            && !terminal(&a.text)
            && (b.text.starts_with(char::is_lowercase) || b.text.starts_with(['$', '£', '€', '¥']))
            && line(a)
            && line(b)
    }) {
        if run.len() >= 3
            && sentence_end(&run[run.len() - 1].text)
            && run
                .iter()
                .skip(1)
                .any(|e| e.text.starts_with(char::is_lowercase))
        {
            let n = run.len();
            for e in &mut run[..n - 1] {
                e.continues = true;
            }
        }
    }
}

pub(crate) fn pages(pages: &[&PageInput], fonts: &[Font]) -> Vec<bool> {
    let counts: Vec<Count> = pages.iter().map(|page| Count::of(page, fonts)).collect();
    let whole = counts
        .iter()
        .copied()
        .fold(Count::default(), Count::plus)
        .prose();
    counts.iter().map(|count| whole || count.prose()).collect()
}

pub(crate) fn code_fonts(pages: &[&PageInput], fonts: &[Font]) -> Vec<Font> {
    let mut uses = vec![(0usize, 0usize); fonts.len()];
    for word in pages.iter().flat_map(|page| &page.words) {
        if let Some((all, accented)) = uses.get_mut(word.font as usize) {
            let foreign = |c: char| c.is_alphabetic() && !c.is_ascii();
            *all += 1;
            *accented += usize::from(word.text.contains(foreign));
        }
    }
    fonts
        .iter()
        .zip(uses)
        .map(|(font, (all, accented))| Font {
            mono: font.mono && accented * 2 < all,
            ..font.clone()
        })
        .collect()
}
