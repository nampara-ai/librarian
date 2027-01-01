//! Match full vertical spans. A midpoint lookup misses partial overlaps near
//! the ends of long labels. A band is charged at most once per candidate pair.
use super::{
    Anchor, Block, Document, LIMIT, Page, PageInput, Rect, RegionKind as Kind, Role, Slot, Stop,
    clip,
};
use crate::layout::Element;
use std::collections::BTreeMap;

const BANDS: usize = 64;

struct Region {
    index: u32,
    kind: Kind,
    bbox: Rect,
    score: f32,
    first: usize,
}

pub(super) fn visual(kind: Kind) -> bool {
    matches!(kind, Kind::Picture | Kind::Table | Kind::Formula)
}

fn role(e: &Element, height: f32) -> Kind {
    match e.role {
        Role::Title => Kind::Title,
        Role::Heading => Kind::SectionHeader,
        Role::Paragraph => Kind::Text,
        Role::ListItem => Kind::ListItem,
        Role::Table => Kind::Table,
        Role::Code => Kind::Code,
        Role::Caption => Kind::Caption,
        Role::Footnote => Kind::Footnote,
        Role::Picture => Kind::Picture,
        Role::Header => Kind::PageHeader,
        Role::PageNumber if e.bbox.y < 0.5 * height => Kind::PageHeader,
        Role::PageNumber | Role::Footer => Kind::PageFooter,
        Role::Hidden => unreachable!("hidden owners are withheld before placement"),
    }
}

fn band(y: f32, height: f32) -> usize {
    ((y / height * BANDS as f32) as usize).min(BANDS - 1)
}

fn charge(budget: &mut usize, n: usize) -> Result<(), &'static str> {
    *budget = budget.checked_sub(n).ok_or(LIMIT)?;
    Ok(())
}

fn regions(p: &PageInput, budget: &mut usize) -> Result<Vec<Region>, &'static str> {
    let raw = p.regions.as_deref().unwrap_or_default();
    let mut proposed: Vec<_> = raw
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            if !(0.30..=1.).contains(&r.score) {
                return None;
            }
            let bbox = clip(r.bbox, p)?;
            Some(Region {
                index: i as u32,
                kind: r.kind,
                bbox,
                score: r.score,
                first: band(bbox.y, p.height),
            })
        })
        .collect();
    proposed.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut distinct: Vec<Region> = Vec::new();
    for r in proposed {
        charge(budget, distinct.len())?;
        if !distinct
            .iter()
            .any(|s| s.bbox.intersection_area(&r.bbox) > 0.82 * s.bbox.area().max(r.bbox.area()))
        {
            distinct.push(r);
        }
    }
    Ok(distinct)
}

fn assign(
    p: &PageInput,
    rs: &[Region],
    slots: &[Slot],
    budget: &mut usize,
) -> Result<Vec<Option<usize>>, &'static str> {
    let mut bins: [Vec<usize>; BANDS] = std::array::from_fn(|_| Vec::new());
    for (i, r) in rs.iter().enumerate() {
        for bin in &mut bins[r.first..=band(r.bbox.bottom(), p.height)] {
            bin.push(i);
        }
    }
    let mut owners = Vec::with_capacity(slots.len());
    for w in slots {
        let start = band(w.bbox.y, p.height);
        let end = band(w.bbox.bottom(), p.height);
        let mut best = None;
        let mut top = (f32::NEG_INFINITY, 0.);
        for (offset, candidates) in bins[start..=end].iter().enumerate() {
            charge(budget, candidates.len())?;
            for &i in candidates {
                let r = &rs[i];
                if r.first.max(start) != start + offset {
                    continue;
                }
                let coverage = r.bbox.intersection_area(&w.bbox) / w.bbox.area();
                if coverage < 0.40 {
                    continue;
                }
                // A picture can contain live labels. Prefer a well-matched
                // text region to the surrounding image on the same ink.
                let score =
                    coverage + 0.18 * r.score - if r.kind == Kind::Picture { 0.4 } else { 0. };
                let rank = (score, -r.bbox.area());
                if rank > top {
                    best = Some(i);
                    top = rank;
                }
            }
        }
        owners.push(best);
    }
    Ok(owners)
}

#[derive(Default)]
struct Claim {
    words: Vec<u32>,
    elements: Vec<u32>,
    bounds: Option<Rect>,
}

impl Claim {
    fn add(&mut self, w: &Slot) {
        self.words.push(w.id);
        if self.elements.last() != Some(&w.element) {
            self.elements.push(w.element);
        }
        self.bounds = Some(self.bounds.map_or(w.bbox, |b| b.union(&w.bbox)));
    }

    fn block(self, anchor: Anchor, kind: Kind, original: Rect, tight: bool) -> Block {
        let edit_bounds = self.bounds.map_or(original, |b| original.union(&b));
        let bbox = if tight && !visual(kind) {
            self.bounds.unwrap_or(original)
        } else {
            original
        };
        Block {
            anchor,
            kind,
            bbox,
            word_bounds: self.bounds,
            edit_bounds,
            words: self.words,
            elements: self.elements,
        }
    }
}

fn backed(p: &PageInput, doc: &Document, elements: &[u32], bbox: Rect) -> bool {
    let matches = |b: &Rect| b.intersection_area(&bbox) > 0.0;
    p.images.iter().chain(&p.drawings).any(matches)
        || elements.iter().any(|&i| {
            let e = &doc.elements[i as usize];
            matches!(e.role, Role::Picture | Role::Table) && matches(&e.bbox)
        })
}

fn check(
    p: &PageInput,
    doc: &Document,
    elements: &[u32],
    page: &mut Page,
    budget: &mut usize,
) -> Result<(), &'static str> {
    for b in &page.blocks {
        let mut table = false;
        let mut picture = false;
        for &i in &b.elements {
            match doc.elements[i as usize].role {
                Role::Table => table = true,
                Role::Picture => picture = true,
                _ => {}
            }
        }
        if table && picture {
            page.stops.insert(Stop::ConflictingOwners);
        }
        if b.kind != Kind::Picture || !b.words.is_empty() || !matches!(b.anchor, Anchor::Region(_))
        {
            continue;
        }
        charge(
            budget,
            p.images.len() + p.drawings.len() + elements.len() + page.blocks.len(),
        )?;
        // Rules and fills can be genuine artwork. Keep the source blocks
        // when a bare picture proposal would surround multiple text groups.
        if !backed(p, doc, elements, b.bbox)
            && page
                .blocks
                .iter()
                .filter(|q| !visual(q.kind) && b.bbox.contains_center(&q.bbox))
                .nth(1)
                .is_some()
        {
            page.stops.insert(Stop::UnconfirmedIllustration);
        }
    }
    Ok(())
}

fn assemble(
    p: &PageInput,
    doc: &Document,
    elements: &[u32],
    slots: &[Slot],
    rs: &[Region],
    budget: &mut usize,
) -> Result<Vec<Block>, &'static str> {
    let mut regions: Vec<Claim> = (0..rs.len()).map(|_| Claim::default()).collect();
    let mut rest = BTreeMap::<u32, Claim>::new();
    let owners = assign(p, rs, slots, budget)?;
    for (w, assigned) in slots.iter().zip(owners) {
        match assigned {
            Some(i) => regions[i].add(w),
            None => rest.entry(w.element).or_default().add(w),
        }
    }
    let mut out = Vec::new();
    for (r, c) in rs.iter().zip(regions) {
        if c.words.is_empty() && (!visual(r.kind) || r.score < 0.50) {
            continue;
        }
        out.push(c.block(Anchor::Region(r.index), r.kind, r.bbox, true));
    }
    for &i in elements {
        let e = &doc.elements[i as usize];
        if e.role == Role::Hidden {
            continue;
        }
        let kind = role(e, p.height);
        let mut c = rest.remove(&i).unwrap_or_default();
        let Some(b) = clip(e.bbox, p).or(c.bounds) else {
            continue;
        };
        if c.words.is_empty() {
            if !e.words.is_empty()
                || e.cells.iter().any(|cell| !cell.words.is_empty())
                || !visual(kind)
            {
                continue;
            }
            charge(budget, rs.len())?;
            if rs
                .iter()
                .any(|r| r.bbox.intersection_area(&b) >= 0.65 * r.bbox.area().min(b.area()))
            {
                continue;
            }
            c.elements.push(i);
        }
        out.push(c.block(Anchor::Element(i), kind, b, !rs.is_empty()));
    }
    out.sort_by(|a, b| {
        a.bbox
            .y
            .total_cmp(&b.bbox.y)
            .then(a.bbox.x.total_cmp(&b.bbox.x))
    });
    Ok(out)
}

pub(super) fn place(
    p: &PageInput,
    doc: &Document,
    elements: &[u32],
    slots: &[Slot],
    page: &mut Page,
) -> Result<(), &'static str> {
    let mut budget = 8_000_000;
    if page.stops.is_empty() {
        let rs = regions(p, &mut budget)?;
        page.blocks = assemble(p, doc, elements, slots, &rs, &mut budget)?;
        check(p, doc, elements, page, &mut budget)?;
    }
    if !page.stops.is_empty() {
        page.blocks = assemble(p, doc, elements, slots, &[], &mut budget)?;
    }
    if page.blocks.iter().map(|b| b.words.len()).sum::<usize>() != slots.len() {
        return Err(super::INVALID);
    }
    Ok(())
}
