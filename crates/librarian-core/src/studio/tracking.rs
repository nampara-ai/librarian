//! Recover spaces in display lettering when each letter is a separate word.
use super::{Block, Layer};
use crate::layout::{Evidence, Origin, PageInput, Role, Word};

fn headline<'a>(page: &'a PageInput, b: &Block) -> Option<Vec<&'a Word>> {
    let e = &b.element;
    if !b.visible()
        || b.layer != Layer::Content
        || b.edited
        || b.marker.is_some()
        || !matches!(e.role, Role::Title | Role::Heading)
        || e.evidence != Evidence::Layout
        || e.origin != Origin::Native
        || !(10..=100).contains(&e.words.len())
        || e.continues
        || e.tight
        || e.font_size <= 0.
        || page
            .links
            .iter()
            .any(|l| l.rect.intersection_area(&e.bbox) > 0.)
    {
        return None;
    }
    match e.spans.as_slice() {
        [] => {}
        [s] if s.start == 0
            && s.end as usize == e.text.len()
            && !s.superscript
            && !s.code
            && s.link.is_none() => {}
        _ => return None,
    }
    let words = e
        .words
        .iter()
        .map(|&i| page.words.get(i as usize))
        .collect::<Option<Vec<_>>>()?;
    let end = words.len() - 1;
    for (i, w) in words.iter().enumerate() {
        let t = w.text.trim();
        if !(t.chars().count() == 1
            && (t.starts_with(char::is_uppercase) || (i == end && matches!(t, "!" | "?"))))
            || w.origin != Origin::Native
            || w.excluded.is_some()
            || w.rotated
            || w.hidden
            || w.superscript_start.is_some()
            || !w.bbox.finite()
            || w.bbox.area() <= 0.
            || w.font != words[0].font
            || (w.size - e.font_size).abs() > 0.025 * e.font_size
        {
            return None;
        }
    }
    if e.text.split_whitespace().collect::<String>()
        != words.iter().map(|w| w.text.trim()).collect::<String>()
    {
        return None;
    }
    Some(words)
}

fn tracked(words: &[&Word], size: f32) -> Option<String> {
    // Require multiple lines of similarly tracked letters, with a distinct,
    // repeated word gap on each. Leave initials and ambiguous runs alone.
    let rows: Vec<_> = words
        .chunk_by(|a, b| (b.bbox.cy() - a.bbox.cy()).abs() < 0.4 * size)
        .collect();
    if rows.len() < 2
        || rows
            .windows(2)
            .any(|r| !(0.8 * size..2.4 * size).contains(&(r[1][0].bbox.cy() - r[0][0].bbox.cy())))
    {
        return None;
    }
    let gap = |a: &Word, b: &Word| (b.bbox.x - a.bbox.right()) / size;
    let mut gaps: Vec<_> = rows
        .iter()
        .flat_map(|row| row.windows(2).map(|w| gap(w[0], w[1])))
        .collect();
    gaps.sort_by(f32::total_cmp);
    let sep = gaps
        .windows(2)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))?;
    if gaps[0] < 0.04
        || sep[0] > 0.42
        || sep[1] < 0.45
        || sep[1] < sep[0] * 1.65
        || sep[1] - sep[0] < 0.2
        || *gaps.last()? > sep[1] * 1.5
    {
        return None;
    }
    let mut out = String::new();
    for row in rows {
        if row.len() < 5 {
            return None;
        }
        if !out.is_empty() {
            out.push(' ')
        }
        let mut breaks = 0;
        let mut run = 0;
        for (j, w) in row.iter().enumerate() {
            if j > 0 && gap(row[j - 1], w) >= sep[1] {
                if run < 2 {
                    return None;
                }
                breaks += 1;
                out.push(' ');
                run = 0;
            }
            let t = w.text.trim();
            if t.starts_with(char::is_uppercase) {
                run += 1
            }
            out.push_str(t);
        }
        if breaks == 0 || run < 2 {
            return None;
        }
    }
    Some(out)
}

pub(super) fn refine(page: &PageInput, blocks: &mut [Block]) {
    for b in blocks {
        let Some(s) = headline(page, b).and_then(|w| tracked(&w, b.element.font_size)) else {
            continue;
        };
        if let [span] = b.element.spans.as_mut_slice() {
            span.end = s.len() as u32
        }
        b.element.text = s;
    }
}
