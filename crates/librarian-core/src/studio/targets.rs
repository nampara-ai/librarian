//! Read-only second-look proposals. Source slots locate ink even when a
//! projected text offset cannot be established. They confer no edit authority.
use super::{Block, Layer, SourceMap, clean, spelling, variants};
use crate::layout::{Origin, PageInput, RasterStatus, Rect, Role, Word};
use std::collections::{BTreeMap, HashMap};

mod subjects;
pub use subjects::SubjectWords;

const MAX_GROUPS: usize = 6;
/// Native lines are cropped singly. A group above holds up to three lines, so
/// this admits the same number of lines per page and pass.
const MAX_NATIVE: usize = 3 * MAX_GROUPS;
/// Words of context on each side of an unmapped native word.
const NEIGHBORS: usize = 3;
/// Ranks from here come from the cleaning plan or a damaged token. Lower
/// ranks are doubts about a spelling and compete for a limited budget.
const FIRM: u8 = 200;
const MAX_FIRM: usize = 2_000;
/// One region per this many scanned words, before the limits below.
const WORDS_PER_REGION: usize = 375;
const MIN_REGIONS: usize = 8;
const MAX_REGIONS: usize = 600;

/// One-based source pages, with crops in displayed top-left points. Crops of
/// scanned prose come first, then native gaps, then contents page numbers.
pub fn targets(map: &SourceMap) -> BTreeMap<u32, Vec<Rect>> {
    targets_for(map, |_| true)
}

/// Only selected, editable pages spend the reread allowance. The entire
/// document still supplies vocabulary and the length used by the budget.
pub fn targets_for(map: &SourceMap, selected: impl Fn(u32) -> bool) -> BTreeMap<u32, Vec<Rect>> {
    checks_for(map, selected)
        .into_iter()
        .map(|(n, checks)| (n, checks.into_iter().map(|c| c.bbox).collect()))
        .collect()
}

/// A phrase crop has context for the optical reader but only one eligible
/// source word. The public rectangle view remains useful for overlays.
pub struct Check {
    pub bbox: Rect,
    pub probe: Option<PhraseProbe>,
}

#[derive(Clone, Copy)]
pub struct PhraseProbe {
    slot: u32,
    kind: ProbeKind,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ProbeKind {
    Spelling,
    Margin,
    Raised,
    Subject,
    Locator { anchor: u32, number: u32 },
}

impl PhraseProbe {
    /// A tiny mark must be read as a complete word between both anchors.
    pub fn raised(self) -> bool {
        self.kind == ProbeKind::Raised
    }

    pub fn subject(self) -> bool {
        self.kind == ProbeKind::Subject
    }

    /// Only the last source slot may carry this second reading.
    /// The adjacent label is read-only context for a single OCR observation.
    pub fn locator(self) -> Option<(usize, u32)> {
        if let ProbeKind::Locator { anchor, number } = self.kind {
            Some((anchor as usize, number))
        } else {
            None
        }
    }

    pub fn slot(self) -> usize {
        self.slot as usize
    }

    pub fn accepts(self, page: &PageInput, reading: &str) -> bool {
        page.words
            .get(self.slot())
            .is_some_and(|w| match self.kind {
                ProbeKind::Spelling => spelling::plausible_reading(&w.text, reading),
                // Reject even a second difference. Context never gets a vote.
                ProbeKind::Margin => w.text.strip_prefix('[') == Some(reading),
                ProbeKind::Raised | ProbeKind::Subject | ProbeKind::Locator { .. } => false,
            })
    }
}

/// Reader plan. Preserve the restriction even when some earlier proposals
/// are covered by a full image and skipped.
pub fn checks_for(map: &SourceMap, selected: impl Fn(u32) -> bool) -> BTreeMap<u32, Vec<Check>> {
    let pages = &map.input.pages;
    // The planner addresses pages by ordinal as well as by number.
    if pages
        .iter()
        .enumerate()
        .any(|(i, p)| p.number as usize != i + 1)
    {
        return BTreeMap::new();
    }
    let scanned = pages
        .iter()
        .any(|p| !p.images.is_empty() && p.words.iter().any(embedded));
    let mut phrases = Vec::new();
    let mut out = if scanned {
        scanned_text(map, &selected, &mut phrases)
    } else {
        BTreeMap::new()
    };
    // The miner counts every unmapped glyph. Clean documents stop here.
    if pages.iter().any(|p| p.bad_chars > 0) {
        native_gaps(map, &mut out, &selected);
    }
    if scanned {
        // Append last. A new crop can suppress a later one through
        // containment, so preserve both earlier sets and their order.
        let mut spare = MAX_FIRM
            .saturating_sub(out.values().map(Vec::len).sum())
            .min(4 * MAX_GROUPS);
        for line in super::contents::locators::lines(map)
            .chain(super::contents::locators::index_lines(map).map(|(line, _)| line))
        {
            if spare == 0 {
                break;
            }
            if !selected(line.page.number) || !line.needed() {
                continue;
            }
            let crops = out.entry(line.page.number).or_default();
            if crops.len() >= MAX_GROUPS || crops.iter().any(|r| r.contains_center(&line.crop)) {
                continue;
            }
            crops.push(line.crop);
            spare -= 1;
        }
        let mut out = as_checks(out);
        // Share the remaining allowance. New phrase crops only fill spare
        // places after every existing text, locator and index crop is known.
        // Run margin checks last so they cannot consume a spelling check's
        // place or change an existing crop by merging neighboring lines.
        phrases.sort_by_key(|p| (p.probe.kind, p.ordinal, p.page.reverse_bits()));
        for band in phrases {
            if spare == 0 {
                break;
            }
            let page = &pages[band.page as usize - 1];
            let crops = out.get(&band.page).map(Vec::as_slice).unwrap_or_default();
            if crops.len() >= MAX_GROUPS {
                continue;
            }
            let rect = snug(page, band.rect, band.em);
            if rect.area() > 0.
                && rect.area() <= 0.1 * page.width * page.height
                && !crops
                    .iter()
                    .any(|prior| prior.bbox.intersection_area(&rect) > 0.)
            {
                out.entry(band.page).or_default().push(Check {
                    bbox: rect,
                    probe: Some(band.probe),
                });
                spare -= 1;
            }
        }
        // A small raised mark alone has too little context. Only spend
        // leftover capacity and never displace an ordinary line check.
        for block in &map.blocks {
            if spare == 0 {
                break;
            }
            let n = block.element.page;
            if !selected(n) {
                continue;
            }
            let Some(p) = n.checked_sub(1).and_then(|i| pages.get(i as usize)) else {
                continue;
            };
            if p.raster_regions.len() > 1024 || p.images.len() > 32 {
                continue;
            }
            for id in raised_slots(p, block) {
                let crops = out.get(&n).map(Vec::as_slice).unwrap_or_default();
                if spare == 0 || crops.len() >= MAX_GROUPS {
                    break;
                }
                let i = id as usize;
                let mark = p.words[i].bbox;
                let before = &p.words[i - 1];
                let after = &p.words[i + 1];
                let em = before.size.min(after.size);
                if !(4.0..=36.0).contains(&em)
                    || before.bbox.right() > after.bbox.x
                    || !p
                        .images
                        .iter()
                        .any(|r| r.area() >= 0.4 * p.width * p.height && r.contains_center(&mark))
                    || p.raster_regions
                        .iter()
                        .any(|r| r.status != RasterStatus::Unread && r.bbox.contains_center(&mark))
                {
                    continue;
                }
                let rect = Rect::from_edges(
                    (mark.cx() - 4.5 * em).min(before.bbox.x - 0.2 * em).max(0.),
                    (mark.y - 0.35 * em).max(0.),
                    (mark.cx() + 4.5 * em)
                        .max(after.bbox.right() + 0.2 * em)
                        .min(p.width),
                    (before.bbox.bottom().max(after.bbox.bottom()) + 0.35 * em).min(p.height),
                );
                if placed(p, rect)
                    && rect.w <= 18. * em
                    && rect.h <= 2.5 * em
                    && !crops
                        .iter()
                        .any(|prior| prior.bbox.intersection_area(&rect) > 0.)
                {
                    out.entry(n).or_default().push(Check {
                        bbox: rect,
                        probe: Some(PhraseProbe {
                            slot: id,
                            kind: ProbeKind::Raised,
                        }),
                    });
                    spare -= 1;
                }
            }
        }
        let mut spare = subjects::append(map, &selected, &mut out, spare);
        // Directory checks use only the remaining slots, after subjects.
        if spare > 0 {
            for (line, number) in super::contents::locators::backward(map) {
                if spare == 0 {
                    break;
                }
                let n = line.page.number;
                if !selected(n) || !line.needed() {
                    continue;
                }
                let Some((anchor, _)) = line.terminal() else {
                    continue;
                };
                let crops = out.get(&n).map(Vec::as_slice).unwrap_or_default();
                if crops.len() >= MAX_GROUPS
                    || crops
                        .iter()
                        .any(|prior| prior.bbox.intersection_area(&line.crop) > 0.)
                {
                    continue;
                }
                out.entry(n).or_default().push(Check {
                    bbox: line.crop,
                    probe: Some(PhraseProbe {
                        slot: line.slot,
                        kind: ProbeKind::Locator { anchor, number },
                    }),
                });
                spare -= 1;
            }
        }
        return out;
    }
    as_checks(out)
}
fn as_checks(rects: BTreeMap<u32, Vec<Rect>>) -> BTreeMap<u32, Vec<Check>> {
    rects
        .into_iter()
        .map(|(n, boxes)| {
            (
                n,
                boxes
                    .into_iter()
                    .map(|bbox| Check { bbox, probe: None })
                    .collect(),
            )
        })
        .collect()
}

/// Current body text outside tables, code, pictures and running matter.
fn prose(block: &Block) -> bool {
    block.layer == Layer::Content
        && !block.removed
        && !block.edited
        && matches!(
            block.element.role,
            Role::Paragraph
                | Role::ListItem
                | Role::Footnote
                | Role::Heading
                | Role::Title
                | Role::Caption
        )
}

/// A dot or ring in a hidden text layer can stand in for a raised number.
/// Quotes, actual digits, native punctuation and single-sided marks do not
/// qualify. The two source neighbors must also surround it in this passage.
pub(super) fn raised_slots<'a>(
    page: &'a PageInput,
    block: &'a Block,
) -> impl Iterator<Item = u32> + 'a {
    let words = if prose(block) && block.element.role == Role::Paragraph {
        block.element.words.as_slice()
    } else {
        &[]
    };
    words.windows(3).filter_map(|ids| {
        let id = ids[1];
        let w = page.words.get(id as usize)?;
        (!w.corroborated
            && matches!(w.text.as_str(), "°" | "˚" | "○" | "◦" | "·" | "•")
            && page.raised_scan_mark(id) == Some((ids[0], ids[2])))
        .then_some(id)
    })
}

struct PhraseBand {
    page: u32,
    probe: PhraseProbe,
    ordinal: usize,
    rect: Rect,
    em: f32,
}

fn scanned_text(
    map: &SourceMap,
    selected: &impl Fn(u32) -> bool,
    phrases: &mut Vec<PhraseBand>,
) -> BTreeMap<u32, Vec<Rect>> {
    let pages = &map.input.pages;
    let plan = clean::plan(map);
    let mut hints = HashMap::new();
    let mut mark = |page, slot, rank: u8| {
        let value = hints.entry((page, slot)).or_insert(0);
        *value = (FIRM + rank).max(*value);
    };
    for q in plan.questions {
        for slot in q.words {
            mark(q.page, slot, 3 + u8::from(q.support > 0));
        }
    }
    for q in plan.unresolved {
        for slot in q.words {
            mark(q.page, slot, 3);
        }
    }
    // Plan retains unresolved OCR conflicts but only a count for unaligned
    // spelling choices. Recover their original coordinates, never search text.
    if plan.unaligned != 0 {
        for v in variants::suggest(&map.input)
            .into_iter()
            .chain(spelling::suggest(&map.input))
        {
            mark(v.page, v.word, 2);
        }
    }

    let mut display = vec![Vec::new(); pages.len()];
    let mut slots = vec![Vec::new(); pages.len()];
    let mut runs = Vec::new();
    let mut names = HashMap::<&str, usize>::new();
    let mut body = vec![Vec::new(); pages.len()];
    for (index, block) in map.blocks.iter().enumerate() {
        let e = &block.element;
        if !prose(block) {
            continue;
        }
        let Some(i) = e.page.checked_sub(1).map(|n| n as usize) else {
            continue;
        };
        let Some(page) = pages.get(i) else { continue };
        if e.role == Role::Paragraph && block.marker.is_none() {
            body[i].push((index, e.words.as_slice()));
        }
        // Visible text also shows the author's vocabulary. Only the slots
        // admitted below can become targets.
        runs.push(spelling::Run {
            page: i,
            words: e
                .words
                .iter()
                .copied()
                .filter(|&id| Some(id) != block.marker)
                .collect(),
        });
        if matches!(e.role, Role::Title | Role::Heading)
            && block.marker.is_none()
            && (1..=16).contains(&e.words.len())
        {
            display[i].push(e.words.as_slice());
        }
        for &id in &e.words {
            let Some(w) = page.words.get(id as usize) else {
                continue;
            };
            if Some(id) == block.marker || !embedded(w) || !placed(page, w.bbox) {
                continue;
            }
            slots[i].push(id);
        }
    }
    for (p, ids) in pages.iter().zip(&mut slots) {
        ids.sort_unstable();
        ids.dedup();
        for &id in ids.iter() {
            let w = &p.words[id as usize];
            if let Some(s) = name(w) {
                *names.entry(s).or_default() += 1;
            }
        }
    }

    let doubts = spelling::doubts(&map.input, &runs);
    let mut read = 0usize;
    let mut found = Vec::new();
    for ((p, ids), headings) in pages.iter().zip(slots).zip(display) {
        if ids.is_empty() {
            continue;
        }
        let area = p.width * p.height;
        // Require a sheet or sizable scan, not a collection of thumbnails.
        let sheets: Vec<_> = p
            .images
            .iter()
            .filter(|r| r.finite() && r.area() >= 0.4 * area)
            .collect();
        if sheets.is_empty() || sheets.len() > 32 || p.raster_regions.len() > 1024 {
            continue;
        }
        let scanned = |rect: Rect| {
            sheets
                .iter()
                .any(|r| r.intersection_area(&rect) >= 0.8 * rect.area())
        };
        let covered = |rect: Rect| {
            p.raster_regions.iter().any(|r| {
                matches!(
                    r.status,
                    RasterStatus::Recognized | RasterStatus::NoText | RasterStatus::NativeCovered
                ) && r.bbox.contains_center(&rect)
            })
        };
        let mut lines = Vec::new();
        for heading in headings {
            let words: Vec<_> = heading
                .iter()
                .filter_map(|&id| p.words.get(id as usize))
                .filter(|w| embedded(w) && placed(p, w.bbox) && scanned(w.bbox) && !covered(w.bbox))
                .collect();
            let Some(rect) = display_mark(&words) else {
                continue;
            };
            // A hidden text layer often records a lower-case ink band.
            // Include the tops of capitals and marks above the baseline.
            let rect = Rect::from_edges(
                rect.x,
                (rect.y - 0.45 * rect.h).max(0.),
                rect.right(),
                rect.bottom(),
            );
            if rect.area() <= 0.08 * area && !covered(rect) {
                lines.push(Line {
                    rect,
                    rank: FIRM - 1,
                });
            }
        }
        let paragraphs = &body[p.number as usize - 1];
        if !paragraphs.is_empty() {
            // Raised marks on short scan captions can look like ordinary
            // digits. Ask for a joint reading within the usual crop budget.
            for &(_, ids) in paragraphs {
                if ids.len() > 24 {
                    continue;
                }
                for pair in ids.windows(2) {
                    if pair[0].checked_add(1) != Some(pair[1])
                        || super::covers::raised_after(p, pair[0]) != Some(pair[1])
                    {
                        continue;
                    }
                    let host = p.words[pair[0] as usize].bbox;
                    let rect = host.union(&p.words[pair[1] as usize].bbox);
                    if placed(p, rect)
                        && rect.area() <= 0.08 * area
                        && scanned(rect)
                        && !covered(rect)
                    {
                        lines.push(Line {
                            rect,
                            rank: FIRM - 1,
                        });
                    }
                }
            }
            let mut heights: Vec<_> = ids.iter().map(|&id| p.words[id as usize].bbox.h).collect();
            let mid = heights.len() / 2;
            let h = *heights.select_nth_unstable_by(mid, f32::total_cmp).1;
            binding_edges(p, paragraphs, h, |r| scanned(r) && !covered(r), &mut lines);
        }
        let mut ink = Vec::new();
        for id in ids {
            let w = &p.words[id as usize];
            let rect = w.bbox;
            if !scanned(rect) {
                continue;
            }
            let mut rank = hints.get(&(p.number, id)).copied().unwrap_or(0);
            if rank == 0 && suspicious(w, &names) {
                rank = FIRM + 2;
            }
            if rank == 0 {
                rank = doubts.ranks.get(&(p.number, id)).copied().unwrap_or(0);
            }
            let mut phrase = doubts.phrases.contains(&(p.number, id));
            // A dark spine can join the first letter of a line in the
            // hidden text layer. Test for the closing bracket after grouping
            // the row, since it may be several words away.
            let mut margin = rank == 0
                && rect.x >= 0.
                && rect.x <= 0.06 * p.width
                && !w.corroborated
                && w.text.strip_prefix('[').is_some_and(|tail| {
                    tail.len() <= 80
                        && tail.chars().nth(2).is_some()
                        && tail.chars().all(char::is_alphabetic)
                });
            if (rank > 0 || phrase || margin) && covered(rect) {
                margin = false;
                rank = 0;
                phrase = false;
            }
            ink.push(Ink {
                slot: id,
                rect,
                margin,
                phrase,
                rank,
                prose: w.text.chars().filter(|c| c.is_alphabetic()).take(2).count() == 2,
            });
        }
        read += ink.len();
        if !selected(p.number) {
            continue;
        }
        if !lines.is_empty() || ink.iter().any(|w| w.rank != 0 || w.phrase || w.margin) {
            for (nth, (rank, crop)) in groups(p, ink, lines, phrases).into_iter().enumerate() {
                found.push(Found {
                    page: p.number,
                    nth,
                    rank,
                    crop,
                });
            }
        }
    }
    budget(found, read)
}

// Binding noise can leave perfectly plausible words between broken ones.
// Look for different kinds of damage at the same body edge, not a spelling.
fn binding_edges(
    p: &PageInput,
    paragraphs: &[(usize, &[u32])],
    h: f32,
    eligible: impl Fn(Rect) -> bool,
    lines: &mut Vec<Line>,
) {
    struct Start {
        block: usize,
        y: f32,
        rect: Rect,
        signal: u8,
        repeat: bool,
    }
    let base = |w: &Word| {
        if w.baseline > 0. && (w.baseline - w.bbox.bottom()).abs() <= h {
            w.baseline
        } else {
            w.bbox.bottom()
        }
    };
    let mut starts = Vec::new();
    for &(block, ids) in paragraphs {
        let mut words: Vec<_> = ids
            .iter()
            .filter_map(|&id| p.words.get(id as usize))
            .filter(|w| embedded(w) && placed(p, w.bbox))
            .collect();
        words.sort_by(|a, b| base(a).total_cmp(&base(b)));
        let mut rest = words.as_mut_slice();
        while let Some(first) = rest.first() {
            let y = base(first);
            let n = rest.partition_point(|w| base(w) - y <= 0.4 * h);
            let (row, tail) = rest.split_at_mut(n);
            rest = tail;
            if n < 3 {
                continue;
            }
            row.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            let head = row[0];
            let chunk = &row[..3];
            let rect = chunk.iter().fold(head.bbox, |r, w| r.union(&w.bbox));
            if rect.h > 1.8 * h
                || rect.w > 32. * h
                || !eligible(rect)
                || !eligible(head.bbox)
                || chunk
                    .windows(2)
                    .any(|w| w[1].bbox.x - w[0].bbox.right() > 1.6 * h)
                || !chunk[1..]
                    .iter()
                    .all(|w| w.bbox.h >= 0.55 * h && w.text.contains(char::is_alphabetic))
            {
                continue;
            }
            let s = head.text.trim();
            let signal = if s.contains(char::is_numeric) || head.corroborated {
                0
            } else if head.bbox.h.min(head.bbox.w) < 0.1 * h
                && (head.bbox.bottom() - row[1].bbox.bottom()).abs() <= 0.35 * h
            {
                1
            } else if s.starts_with([']', '|'])
                || (s.starts_with('[') && !chunk.iter().any(|w| w.text.contains(']')))
            {
                2
            } else if s.strip_prefix('I').is_some_and(|tail| {
                let mut letters = tail.chars();
                letters.next().is_some_and(char::is_uppercase)
                    && letters.next().is_some_and(char::is_lowercase)
                    && letters.next().is_some_and(char::is_lowercase)
            }) {
                3
            } else {
                0
            };
            starts.push(Start {
                block,
                y,
                rect,
                signal,
                repeat: head.text == row[1].text
                    && head.text.len() <= 5
                    && head.text.chars().all(char::is_alphabetic),
            });
        }
    }
    if starts.len() < 3 {
        return;
    }
    let mut edges: Vec<_> = starts.iter().map(|s| s.rect.x).collect();
    let mid = edges.len() / 2;
    let edge = *edges.select_nth_unstable_by(mid, f32::total_cmp).1;
    // Estimate actual row pitch. OCR rectangles often enclose just the ink of
    // lower-case letters and are less than half the printed line height.
    let mut pitches: Vec<_> = starts
        .windows(2)
        .filter(|w| w[0].block == w[1].block)
        .map(|w| w[1].y - w[0].y)
        .filter(|&d| (h..=4. * h).contains(&d))
        .collect();
    if pitches.is_empty() {
        return;
    }
    let mid = pitches.len() / 2;
    let pitch = *pitches.select_nth_unstable_by(mid, f32::total_cmp).1;
    let aligned = |s: &Start| (s.rect.x - edge).abs() <= if s.repeat { 2.5 * h } else { 1.25 * h };
    for run in starts.chunk_by(|a, b| {
        let gap = (b.y - a.y) / pitch;
        aligned(a)
            && aligned(b)
            && b.block <= a.block + 1
            && (0.67..=if b.block == a.block { 1.4 } else { 1.75 }).contains(&gap)
    }) {
        // Require two different signals on nearby rows. Only expand to other
        // visibly damaged starts or the immediate neighbours of the cluster.
        for (i, a) in run.iter().enumerate() {
            let marked = a.signal != 0 || (a.repeat && a.rect.x > edge + 0.6 * h);
            let distance = if marked { 5 } else { 2 };
            let window = &run[i.saturating_sub(distance)..(i + distance + 1).min(run.len())];
            if !window.iter().enumerate().any(|(j, s)| {
                s.signal != 0
                    && window
                        .iter()
                        .skip(j + 1)
                        .take(2)
                        .any(|t| t.signal != 0 && s.signal != t.signal)
            }) {
                continue;
            }
            if !marked
                && !run[i.saturating_sub(1)..(i + 2).min(run.len())]
                    .iter()
                    .any(|x| x.signal != 0)
            {
                continue;
            }
            let mut rect = a.rect;
            if a.repeat && a.rect.x > edge {
                rect.w += a.rect.x - edge;
                rect.x = edge;
            }
            lines.push(Line {
                rect,
                rank: if marked { FIRM + 1 } else { FIRM - 2 },
            });
        }
    }
}

struct Found {
    page: u32,
    nth: usize,
    rank: u8,
    crop: Rect,
}

impl Found {
    // Reversed page bits visit a document evenly, so equal evidence near its
    // end is not always the first to be dropped.
    fn priority(&self) -> (std::cmp::Reverse<u8>, usize, u32) {
        (
            std::cmp::Reverse(self.rank),
            self.nth,
            self.page.reverse_bits(),
        )
    }
}

/// Part of one printed line: positions first..=last in a block's word list.
struct Span {
    first: usize,
    last: usize,
    rect: Rect,
    /// Line height to assume where the ink itself is only a dot or a dash.
    em: f32,
    rank: u8,
}

// A visible native word with a glyph the font does not map. It needs no image
// or OCR layer, since the reader is given the rendered page. Existing crops
// keep their order and their budget, and these take what is left of it.
fn native_gaps(
    map: &SourceMap,
    out: &mut BTreeMap<u32, Vec<Rect>>,
    selected: &impl Fn(u32) -> bool,
) {
    let pages = &map.input.pages;
    let mut lines = BTreeMap::<usize, Vec<Span>>::new();
    for block in map.blocks.iter().filter(|b| prose(b)) {
        let e = &block.element;
        let Some(i) = e.page.checked_sub(1).map(|n| n as usize) else {
            continue;
        };
        let Some(page) = pages
            .get(i)
            .filter(|p| p.bad_chars > 0 && p.raster_regions.len() <= 1024 && selected(p.number))
        else {
            continue;
        };
        let chosen = out.get(&page.number).map_or(&[][..], Vec::as_slice);
        let mut spans: Vec<Span> = Vec::new();
        for (at, &id) in e.words.iter().enumerate() {
            let Some(w) = page.words.get(id as usize) else {
                continue;
            };
            let Some(rank) = unmapped(w) else { continue };
            if Some(id) == block.marker
                || !printed(w)
                || !placed(page, w.bbox)
                || !fits(page, w.bbox)
                || examined(page, chosen, w.bbox)
            {
                continue;
            }
            let mut next = context(page, &e.words, at, 0, rank);
            if let Some(prev) = spans.last_mut()
                && next.first <= prev.last
            {
                let both = prev.rect.union(&next.rect);
                if fits(page, both) {
                    prev.last = prev.last.max(next.last);
                    prev.rect = both;
                    prev.em = prev.em.max(next.em);
                    prev.rank = prev.rank.max(rank);
                    continue;
                }
                if at <= prev.last {
                    prev.rank = prev.rank.max(rank);
                    continue;
                }
                // Too large for one crop. Share no neighbor, or the planner
                // could take the second crop for a repeat of the first.
                next = context(page, &e.words, at, prev.last + 1, rank);
            }
            spans.push(next);
        }
        if !spans.is_empty() {
            lines.entry(i).or_default().append(&mut spans);
        }
    }

    let mut found = Vec::new();
    for (i, mut spans) in lines {
        let page = &pages[i];
        spans.sort_by_key(|s| std::cmp::Reverse(s.rank));
        for (nth, s) in spans.into_iter().take(MAX_NATIVE).enumerate() {
            found.push(Found {
                page: page.number,
                nth,
                rank: s.rank,
                crop: snug(page, s.rect, s.em),
            });
        }
    }
    found.sort_by_key(Found::priority);
    let mut room = MAX_FIRM.saturating_sub(out.values().map(Vec::len).sum::<usize>());
    for f in found {
        if room == 0 {
            break;
        }
        // Append rather than sort. The planner drops a crop centered in an
        // earlier one, so a native line must never precede a scanned region.
        let crops = out.entry(f.page).or_default();
        if !crops.iter().any(|c| c.contains_center(&f.crop)) {
            crops.push(f.crop);
            room -= 1;
        }
    }
}

// A lone replacement is often a bullet or an ornament. Read damaged words
// first when a page has more lines than one pass admits.
fn unmapped(w: &Word) -> Option<u8> {
    match w.text.matches('\u{fffd}').count() {
        0 => None,
        1 if !w.text.contains(char::is_alphanumeric) => Some(FIRM),
        _ => Some(FIRM + 2),
    }
}

/// Upright native text that is painted on the page.
fn printed(w: &Word) -> bool {
    w.excluded.is_none()
        && w.origin == Origin::Native
        && !w.hidden
        && !w.rotated
        && w.quarter_turns == 0
}

/// The visible word lies in a region already read, or in a crop chosen above.
fn examined(p: &PageInput, chosen: &[Rect], r: Rect) -> bool {
    let ink = Rect::from_edges(
        r.x.max(0.),
        r.y.max(0.),
        r.right().min(p.width),
        r.bottom().min(p.height),
    );
    let holds = |b: &Rect| b.intersection_area(&ink) >= 0.9 * ink.area();
    chosen.iter().any(holds)
        || p.raster_regions
            .iter()
            .any(|r| r.status != RasterStatus::Unread && holds(&r.bbox))
}

/// Keep a crop within the page share allowed to a scanned region, assuming
/// the largest padding.
fn fits(p: &PageInput, r: Rect) -> bool {
    (r.w + 1.3 * r.h) * 1.7 * r.h <= 0.1 * p.width * p.height
}

// Walk the block's own reading order from a placed word, no further left than
// `floor`. Whole words only, and none across a gutter or a line break.
fn context(p: &PageInput, ids: &[u32], at: usize, floor: usize, rank: u8) -> Span {
    let seed = &p.words[ids[at] as usize];
    let a = seed.bbox;
    let em = a.h.max(0.5 * seed.size.clamp(0., 0.08 * p.height));
    let word = |i: usize| {
        let w = p.words.get(*ids.get(i)? as usize)?;
        let b = w.bbox;
        // Native boxes hold only ink, so a dash or a comma can miss the
        // vertical center of its line. The baseline still agrees.
        let level = seed.baseline != 0.
            && w.baseline != 0.
            && (seed.baseline - w.baseline).abs() <= 0.25 * em;
        (printed(w)
            && placed(p, b)
            && b.h <= 2.2 * em
            && (level || a.overlap_y(&b) >= 0.5 * a.h.min(b.h)))
        .then_some(b)
    };
    // Past the usual count, continue only through words with no space to cut.
    let beside = |left: Rect, right: Rect, count: usize| {
        if count >= 2 * NEIGHBORS {
            return false;
        }
        let reach = if count < NEIGHBORS {
            1.6 * em.max(left.h).max(right.h)
        } else {
            0.15 * em
        };
        left.cx() < right.cx() && right.x - left.right() <= reach
    };
    let mut span = Span {
        first: at,
        last: at,
        rect: a,
        em,
        rank,
    };
    let mut edge = a;
    while let Some(b) = word(span.last + 1) {
        let both = span.rect.union(&b);
        if !beside(edge, b, span.last - at) || !fits(p, both) {
            break;
        }
        span.last += 1;
        span.rect = both;
        edge = b;
    }
    edge = a;
    while span.first > floor {
        let Some(b) = word(span.first - 1) else { break };
        let both = span.rect.union(&b);
        if !beside(b, edge, at - span.first) || !fits(p, both) {
            break;
        }
        span.first -= 1;
        span.rect = both;
        edge = b;
    }
    span
}

// Firm regions keep their places. Doubts share what remains of an allowance
// proportional to the text, and never less than a third of it.
fn budget(mut found: Vec<Found>, read: usize) -> BTreeMap<u32, Vec<Rect>> {
    found.sort_by_key(Found::priority);
    let firm = found.iter().take_while(|f| f.rank >= FIRM).count();
    let allowance = (read / WORDS_PER_REGION).clamp(MIN_REGIONS, MAX_REGIONS);
    let mut doubts = allowance.saturating_sub(firm).max(allowance / 3);
    // Unfamiliar spellings with no better reading are mostly rare words.
    let mut plain = doubts / 4;
    let mut out = BTreeMap::<u32, Vec<Rect>>::new();
    for (i, f) in found.into_iter().enumerate() {
        if f.rank >= FIRM {
            if i >= MAX_FIRM {
                continue;
            }
        } else {
            if doubts == 0 {
                break;
            }
            if f.rank <= spelling::PLAIN {
                if plain == 0 {
                    break;
                }
                plain -= 1;
            }
            doubts -= 1;
        }
        out.entry(f.page).or_default().push(f.crop);
    }
    for crops in out.values_mut() {
        crops.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
    }
    out
}

fn embedded(w: &Word) -> bool {
    w.excluded.is_none()
        && !w.rotated
        && w.quarter_turns == 0
        && (w.origin == Origin::OcrLayer || (w.origin == Origin::Native && w.hidden))
}

fn placed(p: &PageInput, r: Rect) -> bool {
    r.finite()
        && r.w > 0.
        && r.h > 0.
        && r.h <= p.height * 0.08
        && r.w <= p.width
        && r.cx() >= 0.
        && r.cx() <= p.width
        && r.cy() >= 0.
        && r.cy() <= p.height
        && (p.width * p.height).is_finite()
}

fn name(w: &Word) -> Option<&str> {
    if w.hyphen || w.text.len() > 64 {
        return None;
    }
    let s = w.text.trim_matches(|c: char| !c.is_alphanumeric());
    ((5..=32).contains(&s.len())
        && s.starts_with(char::is_uppercase)
        && s.bytes().all(|b| b.is_ascii_alphabetic()))
    .then_some(s)
}

fn suspicious(w: &Word, names: &HashMap<&str, usize>) -> bool {
    if w.hyphen || w.text.len() > 80 {
        return false;
    }
    let s = w
        .text
        .trim_matches(|c: char| "\"'“”‘’«»()[]*,.:;!?…—–".contains(c));
    if s.contains('�') && s.contains(char::is_alphanumeric) {
        return true;
    }
    let b = s.as_bytes();
    if !s.is_ascii() || b.len() < 3 {
        return false;
    }
    // A single letter interrupting a number, not a unit, ordinal or suffix.
    let digits = b.iter().filter(|c| c.is_ascii_digit()).count();
    if digits >= 2
        && b.first().is_some_and(u8::is_ascii_digit)
        && b.last().is_some_and(u8::is_ascii_digit)
        && b.iter()
            .filter(|&&c| !c.is_ascii_digit() && !b".,".contains(&c))
            .count()
            == 1
        && b.iter().any(|c| b"OoIl|SBZ".contains(c))
    {
        return true;
    }
    // A digit or stem between letters in an otherwise lowercase run.
    if b.len() >= 4
        && b[0].is_ascii_alphabetic()
        && b[b.len() - 1].is_ascii_lowercase()
        && b[1..].iter().filter(|c| !c.is_ascii_lowercase()).count() == 1
        && b[1..].iter().any(|c| b"01|I".contains(c))
    {
        return true;
    }
    // A capitalized singleton needs a repeated, case-matched rival. Avoid
    // broad edit distance, particularly for surnames and technical terms.
    let Some(key) = name(w) else { return false };
    if names.get(key) != Some(&1) {
        return false;
    }
    for (from, to) in [
        ("rn", "m"),
        ("m", "rn"),
        ("cl", "d"),
        ("d", "cl"),
        ("vv", "w"),
        ("w", "vv"),
        ("li", "h"),
        ("h", "li"),
        ("I", "l"),
        ("l", "I"),
    ] {
        for (at, _) in key.match_indices(from) {
            let mut rival = key.to_owned();
            rival.replace_range(at..at + from.len(), to);
            if names.get(rival.as_str()).is_some_and(|&n| n >= 3) {
                return true;
            }
        }
    }
    false
}

struct Ink {
    slot: u32,
    rect: Rect,
    phrase: bool,
    margin: bool,
    rank: u8,
    prose: bool,
}

struct Line {
    rect: Rect,
    rank: u8,
}

// Seed at most one crop per short display block. A raised glyph can precede
// its host in source order and fall outside the ordinary center-based row.
fn display_mark(words: &[&Word]) -> Option<Rect> {
    let mut hit: Option<Rect> = None;
    for base in words {
        if base.hyphen || base.text.len() > 80 {
            continue;
        }
        let text = base.text.trim();
        let stem = text.trim_end_matches(|c: char| !c.is_alphabetic());
        let r = base.bbox;
        if !stem.starts_with(char::is_uppercase)
            || stem.chars().count() < 4
            || !stem.chars().all(char::is_alphabetic)
            || r.w < 1.5 * r.h
        {
            continue;
        }
        let candidate = match &text[stem.len()..] {
            "*" | ",," => r,
            "" => {
                let Some(mark) = words.iter().find(|w| {
                    let s = w.text.trim();
                    let b = w.bbox;
                    let gap = b.x - r.right();
                    (s == "*" || (s.len() == 1 && s.as_bytes()[0].is_ascii_digit()))
                        && b.h <= 0.65 * r.h
                        && b.w <= 0.65 * r.h
                        && gap >= -0.2 * r.h
                        && gap <= 0.45 * r.h
                        && b.cy() >= r.y - 0.3 * r.h
                        && b.cy() <= r.y + 0.35 * r.h
                }) else {
                    continue;
                };
                r.union(&mark.bbox)
            }
            _ => continue,
        };
        hit = Some(match hit {
            None => candidate,
            Some(prev) => {
                let both = prev.union(&candidate);
                let h = prev.h.max(candidate.h);
                if both.h <= 1.5 * h && both.w <= prev.w + candidate.w + 1.6 * h {
                    both
                } else {
                    prev
                }
            }
        });
    }
    hit
}

/// Padded crops with their ranks, strongest first.
fn groups(
    p: &PageInput,
    mut ink: Vec<Ink>,
    mut lines: Vec<Line>,
    phrases: &mut Vec<PhraseBand>,
) -> Vec<(u8, Rect)> {
    // A PDF line id can name just one run. Rebuild rows from centers, then
    // split at gutters before expanding a hit to its entire line of prose.
    let mut spelling_count = 0;
    let mut margin_count = 0;
    ink.sort_by(|a, b| a.rect.cy().total_cmp(&b.rect.cy()));
    let mut rest = ink.as_mut_slice();
    while let Some(first) = rest.first() {
        let anchor = first.rect;
        let n = rest
            .iter()
            .take_while(|w| w.rect.cy() - anchor.cy() <= 0.48 * anchor.h)
            .count();
        let (row, tail) = rest.split_at_mut(n);
        rest = tail;
        row.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
        let margin = margin_count < MAX_GROUPS
            && row[0].margin
            && !row
                .iter()
                .any(|w| p.words[w.slot as usize].text.contains(']'));
        for run in row.chunk_by(|a, b| b.rect.x - a.rect.right() <= 1.6 * a.rect.h.max(b.rect.h)) {
            if margin && run[0].slot == row[0].slot && run.len() >= 2 {
                let rect = run
                    .iter()
                    .take(3)
                    .fold(run[0].rect, |r, w| r.union(&w.rect));
                if rect.h <= 1.8 * anchor.h && rect.w <= 32. * anchor.h {
                    phrases.push(PhraseBand {
                        page: p.number,
                        probe: PhraseProbe {
                            slot: run[0].slot,
                            kind: ProbeKind::Margin,
                        },
                        ordinal: margin_count,
                        rect,
                        em: rect.h,
                    });
                    margin_count += 1;
                }
            }
            // A neighbor on either side gives the reader context without
            // opening the entire line. A sole word can sit at a paragraph
            // end. In that case leave room for marks above and below it.
            for (i, word) in run.iter().enumerate().filter(|(_, w)| w.phrase) {
                let ordinal = spelling_count;
                if ordinal >= MAX_GROUPS {
                    break;
                }
                let portion = &run[i.saturating_sub(1)..(i + 2).min(run.len())];
                let rect = portion.iter().fold(word.rect, |r, w| r.union(&w.rect));
                if rect.w >= 3. * rect.h && rect.h <= 2. * anchor.h {
                    let em = if portion.len() == 1 {
                        1.6 * rect.h
                    } else {
                        rect.h
                    };
                    phrases.push(PhraseBand {
                        page: p.number,
                        probe: PhraseProbe {
                            slot: word.slot,
                            kind: ProbeKind::Spelling,
                        },
                        ordinal,
                        rect,
                        em,
                    });
                    spelling_count += 1;
                }
            }
            let rank = run.iter().map(|w| w.rank).max().unwrap_or(0);
            if rank == 0 || run.len() < 2 || !run.iter().any(|w| w.prose) {
                continue;
            }
            let rect = run.iter().fold(run[0].rect, |r, w| r.union(&w.rect));
            if rect.w >= 3. * rect.h && rect.h <= 2. * anchor.h {
                lines.push(Line { rect, rank });
            }
        }
    }
    // Stable priority under the page budget. Only join aligned, adjacent
    // suspect lines; cap growth so a noisy paragraph cannot chain indefinitely.
    lines.sort_by_key(|l| std::cmp::Reverse(l.rank));
    let mut selected: Vec<(u8, Rect)> = Vec::new();
    for line in lines {
        let r = line.rect;
        let firm = line.rank >= FIRM;
        let mut joined = false;
        for (rank, group) in &mut selected {
            // A doubt never changes the crop of a firm region. Between doubts
            // allow for the largest padding, which could exceed the crop limit.
            if (*rank >= FIRM) != firm {
                continue;
            }
            let both = group.union(&r);
            if group.overlap_x(&r) >= 0.6 * group.w.min(r.w)
                && both.h <= group.h + 1.75 * r.h
                && both.h <= 3.2 * r.h
                && both.area() <= 0.08 * p.width * p.height
                && (firm || (both.w + 1.3 * both.h) * 1.7 * both.h <= 0.1 * p.width * p.height)
            {
                *group = both;
                joined = true;
                break;
            }
        }
        if !joined && selected.len() < MAX_GROUPS {
            selected.push((line.rank, r));
        }
    }
    let mut out: Vec<(u8, Rect)> = Vec::new();
    for (rank, r) in selected {
        let crop = padded(p, r);
        if crop.area() > 0.
            && crop.area() <= 0.1 * p.width * p.height
            && !out.iter().any(|(_, prior)| {
                prior.intersection_area(&crop) > 0.5 * prior.area().min(crop.area())
            })
        {
            out.push((rank, crop));
        }
    }
    out
}

fn padded(p: &PageInput, r: Rect) -> Rect {
    snug(p, r, r.h)
}
fn snug(p: &PageInput, r: Rect, em: f32) -> Rect {
    let h = em.max(r.h);
    let mut left = (r.x - h * 0.65).max(0.);
    let mut right = (r.right() + h * 0.65).min(p.width);
    let mut top = (r.y - h * 0.35).max(0.);
    let mut bottom = (r.bottom() + h * 0.35).min(p.height);
    // Split available whitespace with neighboring ink, including non-target
    // material. Never shrink through the source boxes themselves.
    for w in &p.words {
        let b = w.bbox;
        if w.excluded.is_some() || !placed(p, b) {
            continue;
        }
        if b.overlap_y(&r) > 0. {
            if b.right() <= r.x {
                left = left.max((b.right() + r.x) * 0.5);
            }
            if b.x >= r.right() {
                right = right.min((b.x + r.right()) * 0.5);
            }
        }
        if b.right() > left && b.x < right {
            if b.bottom() <= r.y {
                top = top.max((b.bottom() + r.y) * 0.5);
            }
            if b.y >= r.bottom() {
                bottom = bottom.min((b.y + r.bottom()) * 0.5);
            }
        }
    }
    Rect::from_edges(left, top, right, bottom)
}
