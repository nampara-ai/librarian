//! Language hints for displayed material. Classify from syntax alone. The
//! printed payload, including prompts and incomplete lines, stays verbatim.
use super::{Element, Role};

fn input(line: &str) -> bool {
    line.trim_start()
        .strip_prefix("In [")
        .and_then(|s| s.split_once("]:"))
        .is_some_and(|(n, _)| n.trim().bytes().all(|c| c.is_ascii_digit()))
}

fn python(line: &str) -> bool {
    let s = line.trim();
    s.starts_with("def ") && s.contains('(') && s.ends_with(':')
        || s.starts_with("from ") && s.contains(" import ")
        || (s.starts_with("print(f'") || s.starts_with("print(f\"")) && s.ends_with(')')
        || s.starts_with("self.") && (s.contains(" = len(") || s.contains(" = sorted("))
        || s.contains(" for ") && s.contains(" in ") && s.contains('[') && s.contains(']')
}

// This is a highlighter hint. A partial record is still partial and a printed
// prompt need not be executable code. Abstain on unrecognised languages.
pub(super) fn language(text: &str) -> &'static str {
    if text.lines().any(python) {
        return "python";
    }
    if text.lines().any(|l| l.trim() == "{")
        && text
            .lines()
            .filter(|s| {
                s.trim_start()
                    .strip_prefix('"')
                    .and_then(|s| s.split_once('"'))
                    .is_some_and(|(name, rest)| {
                        !name.is_empty() && rest.trim_start().starts_with(':')
                    })
            })
            .nth(1)
            .is_some()
    {
        return "json";
    }
    if text.lines().any(|l| {
        let s = l.trim_start();
        s.starts_with("#include <iostream>")
            || s.starts_with("template<")
            || s.starts_with("template <")
            || s.contains("std::") && s.ends_with(';')
    }) {
        return "cpp";
    }
    if text
        .lines()
        .any(|l| l.trim_start().starts_with("SUBROUTINE "))
        && text.lines().any(|l| l.trim() == "END")
    {
        return "fortran";
    }
    ""
}

fn join(a: &Element, b: &Element) -> bool {
    if a.role != Role::Code
        || b.role != Role::Code
        || a.page != b.page
        || a.origin != b.origin
        || !b.text.lines().any(python)
        || b.text.lines().any(input)
        || a.text.lines().chain(b.text.lines()).any(|l| {
            let l = l.trim_start();
            l.starts_with("Out[") || l.starts_with("Out [")
        })
        || !a.font_size.is_finite()
        || !b.font_size.is_finite()
        || a.font_size < 1.0
        || (a.font_size - b.font_size).abs() > 0.4
    {
        return false;
    }
    let gap = (b.bbox.y - a.bbox.bottom()) / a.font_size;
    let indent = (b.bbox.x - a.bbox.x) / a.font_size;
    (0.0..=2.0).contains(&gap)
        && if input(&a.text) {
            (2.0..=9.0).contains(&indent)
        } else {
            indent.abs() <= 0.35 && a.text.lines().any(python)
        }
}

// Blank lines and changes of token colour may break one notebook cell into
// separate blocks. The starts of new input cells are hard boundaries.
pub(super) fn notebook(items: &mut Vec<Element>, flows: &mut Vec<u32>) {
    if items.len() != flows.len()
        || items
            .iter()
            .filter(|e| e.role == Role::Code && input(&e.text))
            .nth(1)
            .is_none()
    {
        return;
    }
    let parts = std::mem::take(items);
    let ids = std::mem::take(flows);
    items.reserve(parts.len());
    flows.reserve(ids.len());
    for (mut part, id) in parts.into_iter().zip(ids) {
        if let Some(prev) = items.last_mut()
            && flows.last() == Some(&id)
            && join(prev, &part)
            && prev.text.len().saturating_add(part.text.len()) < u32::MAX as usize - 2
        {
            let gap = part.bbox.y - prev.bbox.bottom();
            prev.text
                .push_str(if gap > prev.font_size { "\n\n" } else { "\n" });
            let offset = prev.text.len() as u32;
            for span in &mut part.spans {
                span.start += offset;
                span.end += offset;
            }
            prev.text.push_str(&part.text);
            prev.spans.append(&mut part.spans);
            prev.words.append(&mut part.words);
            prev.bbox = prev.bbox.union(&part.bbox);
            prev.confidence = prev.confidence.min(part.confidence);
        } else {
            items.push(part);
            flows.push(id);
        }
    }
}
