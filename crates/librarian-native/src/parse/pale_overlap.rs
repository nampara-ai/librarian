//! A white text object's apparent contrast may belong to an overlapping
//! title. Check both objects on the unsaved page, before merging slots.
//! Keep the source words and ranges even when they have no visible ink.
use super::paint::{self, Inconclusive};
use anyhow::{Result, ensure};
use librarian_core::layout::{Exclusion, Word};
use pdfium_render::prelude::*;
use std::ops::Range;

pub(super) fn inspect(
    page: &PdfPage<'_>,
    chars: &PdfPageTextChars<'_>,
    words: &mut [Word],
    ranges: &[Range<usize>],
    pale: &[usize],
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    if pale.len() < 2
        || !pale
            .iter()
            .any(|&i| words[i].excluded == Some(Exclusion::NoContrast))
    {
        return Ok(());
    }
    ensure!(words.len() == ranges.len(), Inconclusive);
    let mut budget = 2_000_000usize;
    let mut pixels = 4_000_000usize;
    const MAX_ATTEMPTS: usize = 8;
    let mut groups = Vec::new();
    for ids in pale.chunk_by(|&a, &b| {
        b == a + 1 && words[a].line == words[b].line && words[a].font == words[b].font
    }) {
        if !(2..=256).contains(&ids.len())
            || !ids
                .iter()
                .any(|&i| words[i].excluded == Some(Exclusion::NoContrast))
            || ids
                .iter()
                .any(|&i| words[i].hidden || words[i].rotated || ranges[i].is_empty())
        {
            continue;
        }
        let Some(&first) = ids.iter().find(|&&i| words[i].excluded.is_none()) else {
            continue;
        };
        let Some(left) = budget.checked_sub(words.len()) else {
            break;
        };
        budget = left;
        let Some(other) = words.iter().enumerate().position(|(i, w)| {
            w.excluded.is_none()
                && !w.hidden
                && !w.rotated
                && !ranges[i].is_empty()
                && w.bbox.intersection_area(&words[first].bbox) > 0.
                && pale.binary_search(&i).is_err()
        }) else {
            continue;
        };
        groups.push((ids, other));
        if groups.len() == MAX_ATTEMPTS {
            break;
        }
    }
    for (ids, other) in groups {
        check()?;
        let rect = ids
            .iter()
            .map(|&i| words[i].bbox)
            .reduce(|a, b| a.union(&b))
            .ok_or(Inconclusive)?;
        let mut glyphs = Vec::new();
        for &slot in ids {
            for i in ranges[slot].clone() {
                if glyphs.len() >= 4096 {
                    return Ok(());
                }
                glyphs.push(chars.get(i)?);
            }
        }
        let contact = chars.get(ranges[other].start)?;
        if contact.is_generated()? {
            continue;
        }
        let dark = contact.fill_color()?;
        if dark.red().min(dark.green()).min(dark.blue()) >= 252 {
            continue;
        }
        let mut owners = Vec::new();
        for glyph in &glyphs {
            if glyph.is_generated()? {
                break;
            }
            let c = glyph.fill_color()?;
            if c.red().min(c.green()).min(c.blue()) < 252 {
                break;
            }
            let o = glyph.text_object()?;
            if o.render_mode() != PdfPageTextRenderMode::FilledUnstroked {
                break;
            }
            let owner = PdfPageObject::Text(o);
            if !owner.is_active()? {
                break;
            }
            owners.push(owner);
        }
        if owners.len() != glyphs.len() {
            continue;
        }
        let Some(first) = owners.first() else {
            continue;
        };
        let (x, y) = ((rect.x * 2.).floor() - 4., (rect.y * 2.).floor() - 4.);
        let w = ((rect.right() * 2.).ceil() + 4. - x) as i32;
        let h = ((rect.bottom() * 2.).ceil() + 4. - y) as i32;
        if !rect.finite() || !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            continue;
        }
        let count = w as usize * h as usize;
        let Some(balance) = pixels.checked_sub(count * 5) else {
            continue;
        };
        pixels = balance;
        let config = PdfRenderConfig::new()
            .set_fixed_size(w, h)
            .clip(0, 0, w, h)
            .set_clear_color(PdfColor::WHITE)
            .render_form_data(false)
            .limit_render_image_cache_size(true)
            .reset_matrix(PdfMatrix::new(2., 0., 0., 2., -x, -y))?;
        let mut view = || -> Result<Vec<u8>> {
            check()?;
            let b = page.render_with_config(&config)?;
            ensure!(b.width() == w && b.height() == h, Inconclusive);
            let v = b.as_rgba_bytes();
            ensure!(v.len() == count * 4, Inconclusive);
            Ok(v)
        };
        let top = contact.text_object()?;
        if top.render_mode() != PdfPageTextRenderMode::FilledUnstroked {
            continue;
        }
        let top = PdfPageObject::Text(top);
        if !top.is_active()? {
            continue;
        }
        let base = view()?;
        let same = paint::without_text(glyphs[0].text_object()?, || {
            // Borrowed glyph handles identify the owner, even for colliding
            // boxes. No prefix of a multi-object word can clear its suffix.
            for o in &owners {
                if o.is_active()? {
                    return Ok(false);
                }
            }
            Ok(top.is_active()? && view()? == base)
        })?;
        let blank = same
            && paint::without_text(contact.text_object()?, || {
                ensure!(first.is_active()?, Inconclusive);
                let paper = view()?;
                if paper == base || !paper.chunks_exact(4).all(|p| p[..3] == [255; 3]) {
                    return Ok(false);
                }
                paint::without_text(glyphs[0].text_object()?, || Ok(view()? == paper))
            })?;
        ensure!(view()? == base, Inconclusive);
        if blank {
            for &slot in ids {
                if words[slot].excluded.is_none() {
                    words[slot].excluded = Some(Exclusion::NoContrast);
                }
            }
        }
    }
    Ok(())
}
