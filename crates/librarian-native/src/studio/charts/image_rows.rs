//! A presentation can combine separate images, paths and shadow layers in
//! one plot. Read their visible union, never the size of the bounding image.
//! A row is useful only as a way to join *already printed* words. It cannot
//! supply a measurement, a missing category, a legend or a zero.
use super::{ChartRegion, citation_counts, region};
use crate::parse::chart_scene;
use image::RgbImage;
use librarian_charts::{Chart, Frame, Ink, Kind, Scene, Source, charts};
use librarian_core::layout::{Element, PageInput};
use std::collections::BTreeSet;

#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub(super) struct Evidence {
    /// Actual dimensions of two page renders, in pixels.
    render_pixels: [[u32; 2]; 2],
    /// Horizontal runs in page points, top to bottom. These describe
    /// visible paint and are not PDF objects or calibrated values.
    frames: Vec<Frame>,
}

struct Row {
    frame: Frame,
    ink: Ink,
}

fn windows(scene: &Scene) -> Vec<Frame> {
    if !(1..=200).contains(&scene.images.len()) || scene.words.len() > 2_000 {
        return Vec::new();
    }
    let mut areas = Vec::new();
    let mut budget = 2.0 * scene.width * scene.height;
    for &f in &scene.images {
        if !f.finite()
            || f.x0 < 12.
            || f.y0 < 0.
            || f.x1 > scene.width - 12.
            || f.y1 > scene.height
            || f.w() <= 20.
            || f.h() <= 38.
        {
            continue;
        }
        // One picture may contain just the first and last rows. Include
        // the other pictures with the same baseline in its vertical span.
        let mut rect = f;
        for other in &scene.images {
            if (other.x0 - f.x0).abs() < 0.75
                && other.y0 >= f.y0 - 1.
                && other.y1 <= f.y1 + 1.
                && other.x1 <= scene.width
            {
                rect.x1 = rect.x1.max(other.x1);
            }
        }
        let nearby = scene.words.iter().filter(|w| {
            w.angle == 0.
                && w.frame.x0 > rect.x0
                && w.frame.x0 < rect.x1 + 30.
                && w.frame.cy() > rect.y0
                && w.frame.cy() < rect.y1
                && percent(&w.text).is_some()
        });
        if nearby.take(4).count() < 4 {
            continue;
        }
        budget -= rect.area();
        if budget < 0. || areas.len() >= 12 {
            return Vec::new();
        }
        areas.push(rect);
    }
    areas
}

fn percent(s: &str) -> Option<u32> {
    let d = s.strip_suffix('%')?;
    if d.len() > 3 || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    d.parse::<u32>().ok().filter(|n| (1..=100).contains(n))
}

fn coloured([r, g, b]: Ink) -> bool {
    r.max(g).max(b) - r.min(g).min(b) >= 24
}

fn similar(a: Ink, b: Ink) -> bool {
    a.into_iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 18)
}

struct Paint {
    top: u32,
    height: u32,
    tip: u32,
    ink: Ink,
}

impl Paint {
    fn sample(&self, image: &RgbImage, x: u32, part: u32) -> Ink {
        image.get_pixel(x, self.top + self.height * part / 4).0
    }

    // Check the interior at three heights, including every column of a
    // long bar. On a very short bar a dark rim can reach into the middle
    // fifths. Require the same edge at the same pixel offsets on at least
    // two longer bars, where it cannot affect the interior.
    fn continuous(&self, image: &RgbImage, left: u32, rim: u32, rows: &[Self]) -> bool {
        let width = self.tip - left;
        let start = (width / 5).min(rim);
        let end = (width * 8 / 10 + 1).max(width.saturating_sub(rim));
        let mut bevel = false;
        for part in 1..4 {
            for dx in start..end {
                let pixel = self.sample(image, left + dx, part);
                if !similar(self.ink, pixel) {
                    if width - dx > rim
                        || width <= 2 * rim
                        || pixel
                            .into_iter()
                            .zip(self.ink)
                            .any(|(c, mid)| c > mid.saturating_add(18))
                    {
                        return false;
                    }
                    bevel = true;
                }
            }
        }
        if !bevel {
            return true;
        }
        rows.iter()
            .filter(|other| {
                other.tip - left >= 5 * rim
                    && other.tip - left >= 2 * width
                    && similar(self.ink, other.ink)
                    && (1..4).all(|part| {
                        (1..=rim).all(|d| {
                            similar(
                                self.sample(image, self.tip - d, part),
                                other.sample(image, other.tip - d, part),
                            )
                        })
                    })
            })
            .take(2)
            .count()
            == 2
    }
}

// One contiguous run starting at the baseline. Reject sloping ends and
// changes of fill in the interior. A bevel or hairline may occupy the rim.
fn runs(scene: &Scene, area: Frame, image: &RgbImage) -> Option<Vec<Row>> {
    let sx = image.width() as f32 / scene.width;
    let sy = image.height() as f32 / scene.height;
    if sx < 1. || sy < 1. || sx > 12. || sy > 12. {
        return None;
    }
    let left = (area.x0 * sx).round() as u32;
    let right = ((area.x1 * sx).round() as u32).min(image.width());
    let top = (area.y0 * sy).round() as u32;
    let bottom = ((area.y1 * sy).round() as u32).min(image.height());
    let min_width = ((1.6 * sx).round() as u32).max(2);
    let inset = (1.8 * sx).ceil() as u32;
    let mut rows = Vec::new();
    let mut tips = Vec::new();
    for y in top..=bottom {
        if y < bottom {
            let mut width = 0;
            let mut end = None;
            for x in left..right {
                if coloured(image.get_pixel(x, y).0) {
                    width += 1;
                    if width >= min_width {
                        end = Some(x + 1);
                    }
                } else {
                    if end.is_some() || x - left >= inset {
                        break;
                    }
                    width = 0;
                }
            }
            if let Some(x) = end {
                tips.push(x);
                continue;
            }
        }
        let height = tips.len() as u32;
        if height as f32 >= 3. * sy {
            let start = y - height;
            let median = tips.len() / 2;
            let tip = *tips.select_nth_unstable(median).1;
            if rows.len() >= 80
                || ((tip - left) as f32) < 2. * sx
                || tips
                    .iter()
                    .filter(|&&x| x.abs_diff(tip) as f32 <= sx)
                    .count()
                    * 100
                    < tips.len() * 82
            {
                return None;
            }
            let ink = image.get_pixel((left + tip) / 2, start + height / 2).0;
            if !coloured(ink) {
                return None;
            }
            rows.push(Paint {
                top: start,
                height,
                tip,
                ink,
            });
        }
        tips.clear();
    }
    if rows.len() < 4 || !rows.iter().all(|r| r.continuous(image, left, inset, &rows)) {
        return None;
    }
    Some(
        rows.into_iter()
            .map(|r| Row {
                frame: Frame::new(
                    area.x0,
                    r.top as f32 / sy,
                    r.tip as f32 / sx,
                    (r.top + r.height) as f32 / sy,
                ),
                ink: r.ink,
            })
            .collect(),
    )
}

fn registered(scene: &Scene, area: Frame, images: &[RgbImage; 2]) -> Option<Vec<Row>> {
    let a = runs(scene, area, &images[0])?;
    let b = runs(scene, area, &images[1])?;
    if a.len() != b.len()
        || a.iter().zip(&b).any(|(p, q)| {
            let (x, y) = (p.frame, q.frame);
            (x.y0 - y.y0).abs() > 1.
                || (x.y1 - y.y1).abs() > 1.
                || (x.x1 - y.x1).abs() > 1.
                || !similar(p.ink, q.ink)
        })
    {
        return None;
    }
    let first = b.first()?.frame;
    let last = b.last()?.frame;
    let step = (last.cy() - first.cy()) / (b.len() - 1) as f32;
    if first.cy() - area.y0 > 0.75 * step || area.y1 - last.cy() > 0.75 * step {
        return None;
    }
    for (i, r) in b.iter().enumerate() {
        let f = r.frame;
        if f.h() * 1.1 > step
            || (f.cy() - first.cy() - i as f32 * step).abs() > 1.2_f32.max(step * 0.04)
            || (f.h() - first.h()).abs() > 1.2_f32.max(first.h() * 0.08)
        {
            return None;
        }
    }
    Some(b)
}

// Preserve every existing reading in its original order and do not
// reinterpret a legend, annotation, second series or a numeric axis.
fn simple(c: &Chart) -> bool {
    c.reading_rotation == 0
        && c.markers.is_empty()
        && c.axes.is_empty()
        && c.notes.is_empty()
        && c.corner.is_none()
        && c.series.len() == 1
        && c.series[0].kind == Kind::Bar
        && c.series[0].name.is_none()
        && c.series[0].group.is_none()
        && c.series[0].axis_index.is_none()
        && c.series[0].values.len() == c.categories.len()
        && c.categories.iter().all(|q| q.group.is_none())
}

fn extends(scene: &Scene, before: &Chart, now: &Chart) -> Option<()> {
    if !simple(before)
        || before.categories.len() >= now.categories.len()
        || before.title != now.title
        || before.words.iter().any(|id| !now.words.contains(id))
    {
        return None;
    }
    let mut order = now.categories.iter().zip(&now.series[0].values);
    for (name, v) in before.categories.iter().zip(&before.series[0].values) {
        let old = v.as_ref()?;
        // Extend a picture fragment only. Even if the words match,
        // retain the existing proposal for a different set of marks.
        let mark = old.bar.as_ref()?;
        if old.source != Source::Printed
            || mark.hollow
            || mark.legend.is_some()
            || !scene.images.contains(&mark.frame)
        {
            return None;
        }
        let (_, hit) = order.find(|(n, u)| {
            *n == name
                && u.as_ref().is_some_and(|p| {
                    p.words == old.words && p.number == old.number && p.text == old.text
                })
        })?;
        let frame = hit.as_ref()?.bar.as_ref()?.frame;
        let original = mark.frame;
        if (frame.x0 - original.x0).abs() > 1.
            || (frame.x1 - original.x1).abs() > 1.
            || (frame.y0 - original.y0).abs() > 1.
            || (frame.y1 - original.y1).abs() > 1.
        {
            return None;
        }
    }
    Some(())
}

fn pair(page: &PageInput, chart: &mut Chart, rows: &[Row]) -> Option<BTreeSet<u32>> {
    if !simple(chart) || chart.categories.len() != rows.len() || !chart.consistent_print() {
        return None;
    }
    let mut slots = BTreeSet::new();
    let mut least = 0.0_f64;
    let mut most = f64::INFINITY;
    let pitch = rows[1].frame.cy() - rows[0].frame.cy();
    let series = &mut chart.series[0];
    series.ink = None;
    for ((cat, v), row) in chart.categories.iter().zip(&mut series.values).zip(rows) {
        let value = v.as_mut()?;
        let f = row.frame;
        let bar = value.bar.as_mut()?;
        if value.source != Source::Printed
            || value.words.len() != 1
            || bar.frame != f
            || bar.hollow
            || bar.legend.is_some()
        {
            return None;
        }
        bar.ink = row.ink;
        let id = value.words[0];
        let amount = page.words.get(id as usize)?;
        let n = f64::from(percent(&amount.text)?);
        if !slots.insert(id)
            || value.text != amount.text
            || value.number != n
            || amount.rotated
            || amount.bbox.x < f.x1 - 0.5
            || amount.bbox.x - f.x1 > 2. * amount.size
            || (amount.bbox.cy() - f.cy()).abs() > pitch * 0.2
        {
            return None;
        }
        // The lengths must be consistent with a common baseline and scale,
        // allowing for rounded integer percentages and a point at the edge.
        // Never turn a length back into a value.
        least = least.max((f64::from(f.w()) - 1.) / (n + 0.5));
        most = most.min((f64::from(f.w()) + 1.) / (n - 0.5));
        if least > most {
            return None;
        }
        let label = &cat.label;
        let mut raw = String::new();
        let mut near = false;
        for &i in &label.words {
            let w = page.words.get(i as usize)?;
            let d = f.x0 - w.bbox.right();
            if d < 0.
                || w.rotated
                || w.hidden
                || w.excluded.is_some()
                || (w.bbox.cy() - f.cy()).abs() > pitch * 0.46
            {
                return None;
            }
            near |= d < 4. * w.size;
            raw.push_str(&w.text);
        }
        if !near
            || !raw
                .split_whitespace()
                .flat_map(str::chars)
                .eq(label.text.split_whitespace().flat_map(str::chars))
        {
            return None;
        }
    }
    Some(slots)
}

pub(super) struct Candidate {
    pub region: ChartRegion,
    pub amounts: BTreeSet<u32>,
}

// Only retry a single sparse region. The first read and its source
// inventory survive until every new label and amount has been checked.
pub(super) fn candidate<'a>(
    scene: &Scene,
    page: &PageInput,
    tables: &[&Element],
    prior: &[Chart],
    render: &impl Fn() -> Option<&'a [RgbImage; 2]>,
) -> Option<Candidate> {
    if prior.len() > 1 || prior.first().is_some_and(|c| !simple(c)) {
        return None;
    }
    let windows = windows(scene);
    if windows.is_empty() {
        return None;
    }
    let images = render()?;
    if images[0].dimensions() == images[1].dimensions() {
        return None;
    }
    let mut plots = windows
        .into_iter()
        .filter_map(|a| registered(scene, a, images));
    let rows = plots.next()?;
    if plots.next().is_some() {
        return None;
    }
    let frames: Vec<_> = rows.iter().map(|r| r.frame).collect();
    // Give the existing picture-bar reader just this candidate. Keep
    // the real page's vector shapes and image count out of the experiment.
    let input = Scene {
        width: scene.width,
        height: scene.height,
        words: scene.words.clone(),
        images: frames.clone(),
        shapes: Vec::new(),
    };
    let mut found = charts(&input);
    if found.len() != 1 {
        return None;
    }
    let mut chart = found.pop()?;
    chart.proven = false;
    if !chart_scene::supported(&chart, page, tables) {
        return None;
    }
    let amounts = pair(page, &mut chart, &rows)?;
    if let Some(c) = prior.first() {
        extends(scene, c, &chart)?;
    }
    let counts = citation_counts(page, std::slice::from_mut(&mut chart));
    if counts.iter().any(|&n| n > 1) {
        return None;
    }
    let mut region = region(page, chart, true, &counts)?;
    if region.cited != rows.len()
        || region.measured != 0
        || region.unresolved != 0
        || region.experimental.is_none()
    {
        return None;
    }
    region.rendered_rows = Some(Evidence {
        render_pixels: images
            .each_ref()
            .map(|image| [image.width(), image.height()]),
        frames,
    });
    Some(Candidate { region, amounts })
}
