use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub(crate) fn index_terms(input: &str) -> std::borrow::Cow<'_, str> {
    if input.is_ascii() || !input.contains(['\u{ad}', 'ﬀ', 'ﬁ', 'ﬂ', 'ﬃ', 'ﬄ', 'ﬅ', 'ﬆ'])
    {
        return input.into();
    }
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '\u{ad}' => (),
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            _ => out.push(c),
        }
    }
    out.into()
}

pub(super) fn reading_match(markdown: &str, needle: &str) -> Option<String> {
    use pulldown_cmark::{Event, Parser, TagEnd};
    if needle.is_empty() || markdown.len() > 2_000_000 {
        return None;
    }
    let mut line = String::new();
    for event in Parser::new_ext(markdown, librarian_core::markdown_options()) {
        match event {
            Event::Text(s) | Event::Code(s) => line.push_str(&s),
            Event::SoftBreak | Event::HardBreak => line.push('\n'),
            Event::InlineHtml(s) if s.as_ref() == "<br>" => line.push('\n'),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::TableCell
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock,
            )
            | Event::Rule
            | Event::FootnoteReference(_)
            | Event::Html(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => {
                if matches_literal(&line, needle) {
                    return Some(line);
                }
                line.clear();
            }
            _ => {}
        }
    }
    matches_literal(&line, needle).then_some(line)
}

pub(super) fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in index_terms(text).nfd().flat_map(char::to_lowercase) {
        match ch {
            '‘' | '’' => out.push('\''),
            '“' | '”' => out.push('"'),
            '‐' | '‑' => out.push('-'),
            'ς' => out.push('σ'),
            c if c.is_whitespace() => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            _ => out.push(ch),
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn joins(end: char, mut adjacent: impl Iterator<Item = char>) -> bool {
    let Some(c) = adjacent.next() else {
        return false;
    };
    let word = |v: char| v.is_alphanumeric() || is_combining_mark(v);
    word(end) && word(c)
        || end.is_numeric()
            && matches!(c, '.' | ',' | '٫' | '٬')
            && adjacent.next().is_some_and(char::is_numeric)
}

pub(super) fn matches_literal(text: &str, needle: &str) -> bool {
    let (Some(first), Some(last)) = (needle.chars().next(), needle.chars().next_back()) else {
        return false;
    };
    let text = folded(text);
    let mut offset = 0;
    while let Some(hit) = text[offset..].find(needle) {
        let start = offset + hit;
        if !joins(first, text[..start].chars().rev())
            && !joins(last, text[start + needle.len()..].chars())
        {
            return true;
        }
        offset = start + first.len_utf8();
    }
    false
}

#[test]
fn verification_agrees_with_edition_highlights() {
    let cases: Vec<(String, String, Vec<String>)> =
        serde_json::from_str(include_str!("../../tests/literal.json")).unwrap();
    for (text, query, expected) in cases {
        assert_eq!(
            matches_literal(&text, &folded(&query)),
            !expected.is_empty(),
            "query {query:?} in {text:?}"
        );
    }
}
