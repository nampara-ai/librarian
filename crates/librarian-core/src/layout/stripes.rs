use super::geom::merge_intervals;
use super::{PageInput, Rect};

const LEAST: usize = 3;
const EDGE: f32 = 3.0;

pub(crate) struct Zone {
    pub bbox: Rect,
    pub bands: Vec<Rect>,
}

pub(crate) fn zones(page: &PageInput, prose: &[Rect], body: f32) -> Vec<Zone> {
    let mut fills: Vec<&Rect> = page
        .fills
        .iter()
        .filter(|r| r.finite() && r.h >= 0.7 * body && r.h <= 8.0 * body)
        .collect();
    if fills.len() < LEAST || fills.len() > 20_000 {
        return Vec::new();
    }
    fills.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.h.total_cmp(&b.h)));
    let mut bands: Vec<Rect> = Vec::new();
    let mut at = 0;
    while at < fills.len() {
        let first = fills[at];
        let own: Vec<&&Rect> = fills[at..]
            .iter()
            .take_while(|r| r.y - first.y <= 1.0)
            .filter(|r| (r.h - first.h).abs() <= 1.0)
            .collect();
        let spans = merge_intervals(own.iter().map(|r| (r.x, r.right())).collect(), 0.5);
        let (left, right) = (spans[0].0, spans[spans.len() - 1].1);
        let covered: f32 = spans.iter().map(|span| span.1 - span.0).sum();
        if covered >= 0.8 * (right - left) && right - left >= 8.0 * body {
            bands.push(Rect::from_edges(left, first.y, right, first.bottom()));
        }
        at += fills[at..]
            .iter()
            .take_while(|r| r.y - first.y <= 1.0)
            .count();
    }
    let mut zones: Vec<Zone> = Vec::new();
    for band in bands {
        let home = zones.iter_mut().rev().find(|zone| {
            let last = zone.bands[zone.bands.len() - 1];
            let gap = band.y - last.bottom();
            let height = last.h.max(band.h);
            (last.x - band.x).abs() <= EDGE
                && !prose.iter().any(|line| {
                    line.y > last.cy() && line.cy() < band.bottom() && line.w > 0.6 * band.w
                })
                && (last.right() - band.right()).abs() <= EDGE
                && gap >= 0.4 * last.h.min(band.h)
                && gap <= 3.0 * height
        });
        match home {
            Some(zone) => {
                zone.bbox = zone.bbox.union(&band);
                zone.bands.push(band);
            }
            None => zones.push(Zone {
                bbox: band,
                bands: vec![band],
            }),
        }
    }
    zones.retain(|zone| zone.bands.len() >= LEAST);
    zones
}

pub(crate) fn parted(zones: &[Zone], above: &Rect, below: &Rect) -> bool {
    zones.iter().any(|zone| {
        let mut edges = zone.bands.iter().flat_map(|band| [band.y, band.bottom()]);
        zone.bbox.overlap_x(above) > 0.0
            && zone.bbox.overlap_x(below) > 0.0
            && edges.any(|edge| edge > above.cy() && edge < below.cy())
    })
}
