//! Replay only the bodies touched by a trace. Source bytes go through the
//! same label, joining and escape decisions as the page. Identical text in
//! two places cannot establish a link.
use super::{
    Edition, Projected, ReadingRange, Role, SourceMap, body_part, contents_row, escape_linked,
    linked_ranges, list_label,
};
use crate::studio::trace::Selection;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::studio) fn selection_ranges(
    map: &SourceMap,
    page: u32,
    items: &mut [Selection],
) -> (String, Vec<ReadingRange>) {
    let mut wanted = BTreeMap::<String, Vec<usize>>::new();
    for (i, s) in items.iter().enumerate() {
        wanted.entry(s.block.clone()).or_default().push(i);
    }
    let (markdown, mut ranges) =
        linked_ranges(map, Edition::Reading, page, |start, body, elements| {
            if elements.iter().any(|(e, _)| wanted.contains_key(&e.id)) {
                locate(map, start, body, elements, &wanted, items);
            }
        });
    ranges.retain(|g| g.blocks.iter().any(|id| wanted.contains_key(id)));
    let mut seen = BTreeSet::new();
    for id in ranges.iter().flat_map(|g| &g.blocks) {
        if !seen.insert(id)
            && let Some(indices) = wanted.get(id)
        {
            for &i in indices {
                items[i].reading_bytes = None;
            }
        }
    }
    (markdown, ranges)
}

fn locate(
    map: &SourceMap,
    start: usize,
    body: &str,
    elements: &[Projected<'_>],
    wanted: &BTreeMap<String, Vec<usize>>,
    items: &mut [Selection],
) {
    let Some(&(first, block)) = elements.first() else {
        return;
    };
    let heading = matches!(first.role, Role::Heading | Role::Title);
    let content = match first.role {
        Role::Table | Role::Code | Role::Picture => return,
        Role::Heading | Role::Title => {
            let level = crate::studio::navigation::heading_level(first);
            body.strip_prefix(&format!("{} ", "#".repeat(level as usize)))
        }
        Role::ListItem => {
            let (_, label, shape) = list_label(map, block, first.text.trim());
            body.trim_start_matches(' ')
                .strip_prefix(&format!("{label} {shape}"))
        }
        _ => Some(body),
    };
    let Some(content) = content else { return };
    let origin = start + (body.len() - content.len());

    let mut spans = Vec::new();
    let mut text = String::new();
    for (index, &(e, b)) in elements.iter().enumerate() {
        if index > 0 && crate::layout::render::continuation_space(elements[index - 1].0, e) {
            text.push(' ');
        }
        let (from, part) = body_part(map, e, b);
        if let Some(indices) = wanted.get(&e.id) {
            // A discretionary hyphen can change the end of the projection.
            // Accept only the unchanged prefix up through this selection.
            for &i in indices {
                let [a, z] = items[i].bytes;
                if items[i].cell.is_none()
                    && a >= from
                    && z <= from + part.len()
                    && e.text
                        .get(..z)
                        .is_some_and(|prefix| b.element.text.starts_with(prefix))
                {
                    spans.push((i, text.len() + (a - from), text.len() + (z - from)));
                }
            }
        }
        text.push_str(part);
    }
    if let Some(leader) = contents_row(map, elements) {
        spans.retain_mut(|(_, a, z)| {
            if *z <= leader.prefix {
                true
            } else if *a >= text.len() - leader.suffix {
                *a = leader.row.len() - (text.len() - *a);
                *z = leader.row.len() - (text.len() - *z);
                true
            } else {
                false
            }
        });
        text = leader.row;
    }

    // Record only requested boundaries. Style markup, index labels or any
    // other unaccounted transformation fail this whole-body replay.
    let mut offsets = BTreeMap::new();
    for &(_, a, z) in &spans {
        offsets.insert(a, None);
        offsets.insert(z, None);
    }
    if offsets.is_empty() {
        return;
    }
    let escaped = escape_linked(&text, !heading, false, |at, emitted| {
        if let Some(slot) = offsets.get_mut(&at) {
            *slot = Some(origin + emitted);
        }
    });
    if escaped == content {
        for (i, a, z) in spans {
            if let (Some(left), Some(right)) = (offsets[&a], offsets[&z]) {
                items[i].reading_bytes = Some([left, right]);
            }
        }
    }
}
