//! Resolve authored headings only against visible text on the destination page.
use super::text::{Ctx, Line};
use super::{Element, Evidence, OutlineItem, Role};
use std::collections::HashMap;

fn normalized(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(Default)]
pub(super) struct Bookmarks<'a> {
    items: Vec<&'a OutlineItem>,
    // None means that two or more bookmarks on this page share the name.
    unique: HashMap<&'a str, Option<(usize, &'a OutlineItem)>>,
}

pub(super) fn by_page(items: &[OutlineItem]) -> HashMap<u32, Bookmarks<'_>> {
    let mut pages = HashMap::<u32, Bookmarks<'_>>::new();
    for (order, item) in items.iter().enumerate() {
        let list = pages.entry(item.page).or_default();
        list.items.push(item);
        list.unique
            .entry(item.title.trim())
            .and_modify(|v| *v = None)
            .or_insert(Some((order, item)));
    }
    pages
}

impl Bookmarks<'_> {
    /// A whole run of separate titles can look like one wrapped display heading.
    /// Split only when every printed line and its vertical step have independent
    /// support. Never use bookmark text as a replacement for a source word.
    pub(super) fn separate(&self, ctx: &Ctx, lines: &[Line]) -> bool {
        if lines.len() < 2 || lines.len() > self.unique.len() {
            return false;
        }
        let mut previous: Option<(usize, f32, f32, f32)> = None;
        for line in lines {
            let label = line.text(ctx);
            let Some(&Some((order, item))) = self.unique.get(label.trim()) else {
                return false;
            };
            let Some(y) = item.y else { return false };
            if !y.is_finite()
                || normalized(&label).len() < 3
                || line.drop_cap
                || line.mono
                || (line.bbox.y - y).abs() > 2. * line.size
            {
                return false;
            }
            if let Some((last, top, baseline, size)) = previous {
                // The PDF may aim just above the title. Absolute offsets can
                // differ by author. Compare the change between the two anchors.
                let step = line.baseline - baseline;
                if order != last + 1
                    || y <= top
                    || step <= 0.
                    || ((y - top) - step).abs() > size.min(line.size)
                {
                    return false;
                }
            }
            previous = Some((order, y, line.baseline, line.size));
        }
        true
    }

    pub(super) fn apply(&self, elements: &mut [Element]) {
        // Normalize each eligible label once. Preserve source order on distance ties.
        let candidates: Vec<_> = elements
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.role, Role::Paragraph | Role::Heading | Role::ListItem))
            .map(|(i, e)| (i, normalized(&e.text), e.bbox.y))
            .collect();
        for item in &self.items {
            let want = normalized(&item.title);
            if want.len() < 3 {
                continue;
            }
            let distance = |y: f32| item.y.map_or(0., |top| (y - top).abs());
            let best = candidates
                .iter()
                .filter(|(_, have, _)| {
                    *have == want
                        || (have.len() >= 4
                            && have.len() * 10 >= want.len() * 6
                            && (want.ends_with(have) || want.starts_with(have)))
                        || (want.len() * 10 >= have.len() * 7 && have.ends_with(&want))
                })
                .min_by(|a, b| distance(a.2).total_cmp(&distance(b.2)));
            if let Some(&(i, _, _)) = best {
                let e = &mut elements[i];
                e.role = Role::Heading;
                e.level = Some(item.level.clamp(1, 6));
                e.evidence = Evidence::Declared;
            }
        }
    }
}
