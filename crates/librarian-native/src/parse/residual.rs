//! A full-page reading can miss a separate paragraph. Look for it using
//! the rendered sheet and the current OCR boxes only. Never consult the
//! old layer, even for the locations at which to retry the reader.
use super::ReadRaster;
use crate::ocr::OcrWord;
use anyhow::Result;
use image::DynamicImage;
use librarian_core::layout::Rect;

fn bounds(word: &OcrWord) -> Rect {
    let [x, y, w, h] = word.rect;
    Rect::new(x, y, w, h)
}

// Measure components of residual ink in a scratch mask. Work is
// bounded separately for text, noise and large continuous dark areas.
fn residual(image: &DynamicImage, words: &[OcrWord], scale: f32) -> Option<Vec<Rect>> {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let mut pixels = image.to_luma8().into_raw();
    let mut budget = pixels.len().saturating_mul(3);
    for word in words {
        let r = bounds(word);
        let x = (r.x as usize).saturating_sub(3).min(width);
        let y = (r.y as usize).saturating_sub(2).min(height);
        let right = (r.right().ceil() as usize).saturating_add(3).min(width);
        let bottom = (r.bottom().ceil() as usize).saturating_add(2).min(height);
        if x >= right || y >= bottom {
            continue;
        }
        budget = budget.checked_sub((right - x) * (bottom - y))?;
        for row in y..bottom {
            pixels[row * width + x..row * width + right].fill(255);
        }
    }
    const INK: u8 = 184;
    let mut remaining = pixels.len() / 8;
    let mut stack = Vec::new();
    let mut glyphs = Vec::new();
    for start in 0..pixels.len() {
        if pixels[start] > INK {
            continue;
        }
        let mut x = start % width;
        let mut y = start / width;
        let (mut r, mut b) = (x, y);
        let mut count = 0;
        stack.push(start);
        pixels[start] = 255;
        while let Some(i) = stack.pop() {
            remaining = remaining.checked_sub(1)?;
            count += 1;
            let (u, v) = (i % width, i / width);
            x = x.min(u);
            y = y.min(v);
            r = r.max(u);
            b = b.max(v);
            if stack.len() > 16_384 {
                return None;
            }
            for j in v.saturating_sub(1)..=(v + 1).min(height - 1) {
                for k in u.saturating_sub(1)..=(u + 1).min(width - 1) {
                    let n = j * width + k;
                    if pixels[n] <= INK {
                        pixels[n] = 255;
                        stack.push(n);
                    }
                }
            }
        }
        let w = (r + 1 - x) as f32;
        let h = (b + 1 - y) as f32;
        if (3.2..=17.).contains(&(h / scale))
            && (0.13..=2.8).contains(&(w / h))
            && (0.10..=0.84).contains(&(count as f32 / (w * h)))
        {
            if glyphs.len() >= 4096 {
                return None;
            }
            glyphs.push(Rect::new(x as f32, y as f32, w, h));
        }
    }
    Some(glyphs)
}

fn median_height(items: &[Rect]) -> f32 {
    let mut heights: Vec<_> = items.iter().map(|r| r.h).collect();
    heights.sort_unstable_by(f32::total_cmp);
    (heights[(heights.len() - 1) / 2] + heights[heights.len() / 2]) * 0.5
}

fn region(items: &[Rect]) -> Rect {
    items
        .iter()
        .copied()
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default()
}

// Single letters, ornaments and isolated fragments don't justify
// another read. Require adjacent character-sized components, then a
// stack of lines with overlapping horizontal extents.
fn paragraphs(mut ink: Vec<Rect>) -> Vec<Vec<Rect>> {
    ink.sort_unstable_by(|a, b| a.cy().total_cmp(&b.cy()));
    let mut lines = Vec::new();
    let mut start = 0;
    while start < ink.len() {
        let mut end = start + 1;
        while end < ink.len() && ink[end].cy() - ink[start].cy() <= 0.38 * ink[end].h {
            end += 1;
        }
        let band = &mut ink[start..end];
        band.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
        let mut i = 0;
        while i < band.len() {
            let mut j = i + 1;
            while j < band.len() && band[j].x - band[j - 1].right() <= 2.4 * band[j].h {
                j += 1;
            }
            let group = &band[i..j];
            if group.len() >= 5 {
                let line = region(group);
                if line.w >= 4. * median_height(group) {
                    lines.push(line);
                }
            }
            i = j;
        }
        start = end;
    }
    if lines.len() > 96 {
        return Vec::new();
    }
    let mut groups: Vec<Vec<Rect>> = Vec::new();
    for line in lines {
        let follows = |prev: &Rect| {
            let size = prev.h.max(line.h);
            let gap = line.y - prev.bottom();
            gap >= -0.1 * size
                && gap <= 1.1 * size
                && line.h.min(prev.h) >= 0.43 * size
                && line.overlap_x(prev) >= 0.65 * line.w.min(prev.w)
        };
        if let Some(group) = groups
            .iter_mut()
            .rev()
            .find(|g| g.last().is_some_and(follows))
        {
            group.push(line);
        } else {
            groups.push(vec![line]);
        }
    }
    groups.retain(|g| g.len() >= 3);
    groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
    groups
}

// Accept an entire group or none of it. Every candidate line must
// match one measured row, span its ink and stay clear of every word
// already read. Do not use a spelling dictionary or any text prior.
fn anchored(words: &[OcrWord], lines: &[Rect], existing: &[OcrWord]) -> bool {
    if words.len() < lines.len() || words.len() > 192 {
        return false;
    }
    let mut rows = vec![None; lines.len()];
    for word in words {
        let rect = bounds(word);
        if word.turn != 0
            || word.ink.is_some()
            || !(0.92..=1.).contains(&word.score)
            || word.text.contains(char::REPLACEMENT_CHARACTER)
            || existing
                .iter()
                .any(|w| rect.intersection_area(&bounds(w)) > 0.)
        {
            return false;
        }
        let Some(index) = lines.iter().position(|r| {
            r.overlap_y(&rect) >= 0.55 * rect.h.min(r.h)
                && (rect.cy() - r.cy()).abs() <= 0.6 * r.h
                && (0.38..=2.1).contains(&(rect.h / r.h))
                && rect.cx() >= r.x - r.h
                && rect.cx() <= r.right() + r.h
        }) else {
            return false;
        };
        let (line, span) = rows[index].get_or_insert((word.line, rect));
        if *line != word.line {
            return false;
        }
        *span = span.union(&rect);
    }
    let mut seen = std::collections::BTreeSet::new();
    lines.iter().zip(rows).all(|(r, row)| {
        row.is_some_and(|(id, b)| {
            seen.insert(id) && b.overlap_x(r) >= 0.82 * r.w && b.w <= r.w + 3. * r.h
        })
    })
}

pub(super) fn complete(
    image: &DynamicImage,
    scale: f32,
    words: &mut Vec<OcrWord>,
    reader: &mut (impl ReadRaster + ?Sized),
) -> Result<()> {
    let area = u64::from(image.width()) * u64::from(image.height());
    if !(12..=4096).contains(&words.len())
        || !(1.25..=4.5).contains(&scale)
        || !(300_000..=11_000_000).contains(&area)
    {
        return Ok(());
    }
    let Some(ink) = residual(image, words, scale) else {
        return Ok(());
    };
    let mut calls = 0;
    for group in paragraphs(ink) {
        if calls == 2 {
            break;
        }
        let body = region(&group);
        let height = median_height(&group);
        if words
            .iter()
            .any(|word| bounds(word).intersection_area(&body.grow(height * 0.25)) > 0.)
        {
            continue;
        }
        let pad = body.grow(2.25 * height);
        let x = pad.x.floor() as u32;
        let y = pad.y.floor() as u32;
        let r = (pad.right().ceil() as u32).min(image.width());
        let b = (pad.bottom().ceil() as u32).min(image.height());
        if r <= x || b <= y || u64::from(r - x) * u64::from(b - y) > (area / 8).min(550_000) {
            continue;
        }
        let crop = Rect::from_edges(x as f32, y as f32, r as f32, b as f32);
        if words
            .iter()
            .any(|w| bounds(w).intersection_area(&crop) > 0.)
        {
            continue;
        }
        calls += 1;
        let mut more = reader.read(&image.crop_imm(x, y, r - x, b - y))?;
        for word in &mut more {
            word.rect[0] += x as f32;
            word.rect[1] += y as f32;
        }
        if !anchored(&more, &group, words) {
            continue;
        }
        let Some(next) = words
            .iter()
            .map(|w| w.line)
            .max()
            .unwrap_or(0)
            .checked_add(1)
        else {
            break;
        };
        let Some(last) = more
            .iter()
            .map(|w| w.line)
            .max()
            .and_then(|line| next.checked_add(line))
        else {
            continue;
        };
        if last >= u32::MAX / 2 {
            continue;
        }
        for word in &mut more {
            word.line += next;
            word.reread = true;
        }
        words.extend(more);
    }
    Ok(())
}
