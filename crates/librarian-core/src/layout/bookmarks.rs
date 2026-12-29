//! Resolve authored headings only against visible text on the destination page.
use super::OutlineItem;
use super::reconstruct::normalized;
use super::text::{Ctx, Line};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Bookmarks<'a> {
    // None means that two or more bookmarks on this page share the name.
    unique: HashMap<&'a str, Option<(usize, &'a OutlineItem)>>,
}

pub(super) fn by_page(items: &[OutlineItem]) -> HashMap<u32, Bookmarks<'_>> {
    let mut pages = HashMap::<u32, Bookmarks<'_>>::new();
    for (order, item) in items.iter().enumerate() {
        let list = pages.entry(item.page).or_default();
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
}
