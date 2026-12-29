//! A page divided by the regions of the page layout model. Every word belongs
//! to one region or to none, and a line of text is never cut by the edge of a
//! region. Words that no region holds keep the measured segmentation.
use super::blocks::{Draft, flow_blocks};
use super::geom::union_all;
use super::regions::{Node, segment};
use super::tables::TableNode;
use super::text::{Ctx, caption_like, lines_from, word_size};
use super::{Element, ModelRegion, PageInput, Rect, RegionKind, Role};

pub(super) struct Pane {
    pub kind: RegionKind,
    pub rank: u32,
    pub score: f32,
    /// The box the model drew.
    pub drawn: Rect,
    pub words: Vec<u32>,
}

/// Whether the regions of the page came with a reading order.
pub(super) fn ordered(page: &PageInput) -> bool {
    let mut regions = page.regions.iter().flatten();
    regions.any(|region| region.order.is_some())
}

/// The regions of text that stand. The model often lists a block and lines or
/// parts of it side by side. The parts divide the block if there are several of
/// them, they fill at least half of it and the model is about as sure of them.
/// Otherwise the block stands and the parts do not.
///
/// A text that takes up most of the page is the page itself: the model says so
/// of pages that it cannot read. The measured segmentation divides them.
fn settled(page: &PageInput) -> Vec<&ModelRegion> {
    const PAGE: f32 = 0.6;
    let sheet = page.width * page.height;
    let regions: Vec<&ModelRegion> = page
        .regions
        .iter()
        .flatten()
        .filter(|region| region.order.is_some() && !region.tabular() && region.bbox.finite())
        .filter(|region| region.kind != RegionKind::Text || region.bbox.area() < PAGE * sheet)
        .collect();
    let within = |inner: &ModelRegion, outer: &ModelRegion| {
        !inner.kind.pictorial()
            && !outer.kind.pictorial()
            && inner.bbox.area() < outer.bbox.area()
            && inner.bbox.intersection_area(&outer.bbox) > 0.8 * inner.bbox.area()
    };
    let whole = |outer: &ModelRegion| {
        let parts = || regions.iter().filter(|inner| within(inner, outer));
        let filled: f32 = parts().map(|part| part.bbox.area()).sum();
        let sure: f32 = parts().map(|part| part.score * part.bbox.area()).sum();
        parts().count() < 2 || filled < 0.5 * outer.bbox.area() || outer.score * filled > 2.0 * sure
    };
    let blocks: Vec<bool> = regions.iter().map(|region| whole(region)).collect();
    regions
        .iter()
        .filter(|inner| {
            let mut outer = regions.iter().zip(&blocks);
            !outer.any(|(outer, whole)| *whole && within(inner, outer))
        })
        .copied()
        .collect()
}

fn titular(kind: RegionKind) -> bool {
    matches!(kind, RegionKind::Title | RegionKind::SectionHeader)
}

/// The smallest region of text around a block.
fn around<'a>(page: &'a PageInput, element: &Element) -> Option<&'a ModelRegion> {
    settled(page)
        .into_iter()
        .filter(|region| !region.kind.pictorial())
        .filter(|region| region.bbox.contains_center(&element.bbox))
        .min_by(|a, b| a.bbox.area().total_cmp(&b.bbox.area()))
}

/// How the model rates a place as a title against its best other reading of it.
fn seen_as_title(region: &ModelRegion) -> f32 {
    let best = |wanted: bool| {
        let rivals = region.also.iter().map(|rival| (rival.kind, rival.score));
        std::iter::once((region.kind, region.score))
            .chain(rivals)
            // The margin is a place. It does not say what stands there.
            .filter(|(kind, _)| *kind != RegionKind::Aside && titular(*kind) == wanted)
            .map(|(_, score)| score)
            .fold(0.01, f32::max)
    };
    best(true) / best(false)
}

/// Whether the model says of a page header that it may also be a title.
pub(super) fn titled(page: &PageInput, element: &Element) -> bool {
    const MAYBE: f32 = 0.2;
    around(page, element).is_some_and(|region| {
        region.kind == RegionKind::PageHeader && seen_as_title(region) > MAYBE
    })
}

/// Whether a block is a heading. The model weighs how the place looks against
/// its other readings of it, the judge how the type of the file is set. Both
/// speak in odds, and the second is discounted because it sees much of what the
/// first sees.
pub(super) fn heads(page: &PageInput, element: &Element, judged: f32) -> Option<bool> {
    // One block in nine is a heading.
    const USUAL: f32 = 0.12;
    const FIGURES: f32 = 0.05;
    const DISCOUNT: f32 = 0.7;
    let region = around(page, element)?;
    if region.kind != RegionKind::Title && caption_like(&element.text) {
        return Some(false);
    }
    let mut seen = seen_as_title(region);
    // The model calls every line at a figure a caption. The type decides
    // whether a line above it, without a number, is its title.
    if region.kind == RegionKind::Caption && leads_figure(page, &element.bbox) {
        seen = seen.max(1.0);
    }
    let count = |of: fn(char) -> bool| element.text.chars().filter(|c| of(*c)).count();
    if 2 * count(|c| c.is_ascii_digit()) > count(char::is_alphabetic) {
        seen *= FIGURES;
    }
    let judged = judged.clamp(0.01, 0.99);
    let typed = judged / (1.0 - judged) / USUAL;
    Some(seen * typed.powf(DISCOUNT) > 1.0)
}

/// Whether the nearest figure or table of the column begins under the block.
fn leads_figure(page: &PageInput, block: &Rect) -> bool {
    let reach = 0.06 * page.height;
    let regions = page.regions.iter().flatten();
    let nearest = regions
        .filter(|region| region.tabular() || region.kind.pictorial())
        .filter(|region| region.bbox.overlap_x(block) > 0.5 * region.bbox.w.min(block.w))
        .map(|region| {
            let (under, over) = (
                region.bbox.y - block.bottom(),
                block.y - region.bbox.bottom(),
            );
            (under.abs().min(over.abs()), under.abs() < over.abs())
        })
        .filter(|(distance, _)| *distance < reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    nearest.is_some_and(|(_, under)| under)
}

/// A table that the model did not see. It reads most of the words as text, or
/// it sees a picture there: the grid of a chart or the frames of a diagram.
/// What the author declared a table is one.
pub(super) fn refuted(ctx: &Ctx, table: &TableNode) -> bool {
    if table.words().any(|id| super::tags::celled(ctx.page, id)) {
        return false;
    }
    let regions = || {
        let regions = ctx.page.regions.iter().flatten();
        regions.filter(|region| region.order.is_some())
    };
    let backed = regions().any(|region| {
        (region.tabular() || region.kind == RegionKind::DocumentIndex)
            && region.bbox.intersection_area(&table.bbox)
                > 0.3 * region.bbox.area().min(table.bbox.area())
    });
    if backed {
        return false;
    }
    let (mut read, mut pictured, mut all) = (0, 0, 0);
    for id in table.words() {
        let word = &ctx.word(id).bbox;
        let held = |pictorial: bool| {
            regions().any(|region| {
                region.kind.pictorial() == pictorial && region.bbox.contains_center(word)
            })
        };
        all += 1;
        if held(true) {
            pictured += 1;
        } else {
            read += usize::from(held(false));
        }
    }
    2 * pictured > all || 2 * read > all && !table.numeric(ctx)
}

/// Whether a drawn grid runs through several tables that the model tells apart,
/// as rules at the same height on both sides of the page or below each other do.
pub(super) fn straddles(page: &PageInput, grid: &Rect) -> bool {
    let regions = page.regions.iter().flatten();
    let tables = regions.filter(|region| region.order.is_some() && region.tabular());
    let crossed =
        tables.filter(|region| region.bbox.intersection_area(grid) > 0.3 * region.bbox.area());
    crossed.count() > 1
}

/// Give each free word to the smallest region around its centre. A picture that
/// was read as a chart is not a region any more.
pub(super) fn cut(ctx: &Ctx, free: &[bool], charts: &[Rect]) -> Vec<Pane> {
    let read = |picture: &Rect| {
        let shared = charts
            .iter()
            .map(|chart| chart.intersection_area(picture))
            .sum::<f32>();
        shared > 0.5 * picture.area()
    };
    let mut panes: Vec<Pane> = settled(ctx.page)
        .into_iter()
        .filter(|region| !(region.kind.pictorial() && read(&region.bbox)))
        .filter_map(|region| {
            Some(Pane {
                kind: region.kind,
                rank: region.order?,
                score: region.score,
                drawn: region.bbox,
                words: Vec::new(),
            })
        })
        .collect();
    let owner = |word: &Rect| {
        (0..panes.len())
            .filter(|&at| panes[at].drawn.contains_center(word))
            .min_by(|&a, &b| panes[a].drawn.area().total_cmp(&panes[b].drawn.area()))
    };
    let words: Vec<u32> = (0..free.len() as u32)
        .filter(|&id| free[id as usize])
        .collect();
    let mut held: Vec<(usize, u32)> = Vec::new();
    for line in lines_from(ctx, &words) {
        let mut ids = line.words;
        ids.sort_by(|a, b| ctx.word(*a).bbox.x.total_cmp(&ctx.word(*b).bbox.x));
        let near = |a: &u32, b: &u32| {
            let (a, b) = (ctx.word(*a), ctx.word(*b));
            b.bbox.x - a.bbox.right() < 0.8 * word_size(a).max(word_size(b))
        };
        for run in ids.chunk_by(near) {
            let owners: Vec<Option<usize>> =
                run.iter().map(|&id| owner(&ctx.word(id).bbox)).collect();
            // The words that a box cut off go with the rest of their run.
            let mut known = owners.iter().flatten();
            let only = known
                .next()
                .copied()
                .filter(|first| known.all(|other| other == first))
                .filter(|_| owners.iter().flatten().count() * 2 >= owners.len());
            for (&id, owner) in run.iter().zip(&owners) {
                if let Some(at) = owner.or(only) {
                    held.push((at, id));
                }
            }
        }
    }
    for (at, id) in held {
        panes[at].words.push(id);
    }
    number_formulas(&mut panes);
    panes
}

/// A number at the edge of the column belongs to the formula on its line.
fn number_formulas(panes: &mut [Pane]) {
    for at in 0..panes.len() {
        if panes[at].kind != RegionKind::FormulaNumber {
            continue;
        }
        let number = panes[at].drawn;
        let formula = (0..panes.len())
            .filter(|&other| {
                let pane = &panes[other];
                pane.kind == RegionKind::Formula
                    && !pane.words.is_empty()
                    && pane.drawn.overlap_y(&number) > 0.5 * number.h
            })
            .min_by(|&a, &b| {
                let gap = |at: usize| (panes[at].drawn.cx() - number.cx()).abs();
                gap(a).total_cmp(&gap(b))
            });
        if let Some(formula) = formula {
            let words = std::mem::take(&mut panes[at].words);
            panes[formula].words.extend(words);
        }
    }
}

/// Put the parts of the page in reading order: the regions by their rank, and
/// everything else after what it follows on the page.
pub(super) fn arrange(
    ctx: &Ctx,
    panes: &[Pane],
    loose: &[u32],
    mut atoms: Vec<Node>,
    rules: &[Rect],
) -> Vec<Node> {
    for (at, pane) in panes.iter().enumerate() {
        if pane.kind.pictorial() || !pane.words.is_empty() {
            atoms.push(Node::Pane(at, pane.bounds(ctx)));
        }
    }
    let nodes = segment(ctx, loose, atoms, rules, None);
    let ranks: Vec<Option<u32>> = nodes.iter().map(|node| rank(ctx, panes, node)).collect();
    let boxes: Vec<Rect> = nodes.iter().map(|node| node.bbox(ctx)).collect();
    let mut last = 0;
    let keys: Vec<u32> = (0..nodes.len())
        .map(|at| {
            if let Some(rank) = ranks[at] {
                last = 4 * rank + 2;
                return 4 * rank + 1;
            }
            // What no region holds follows the region above it in its column, or
            // leads the region below it.
            let bbox = &boxes[at];
            let column = || {
                (0..nodes.len()).filter_map(|other| {
                    let near = &boxes[other];
                    let shared = near.overlap_x(bbox) > 0.3 * near.w.min(bbox.w);
                    ranks[other].filter(|_| shared).map(|rank| (near, rank))
                })
            };
            let above = column()
                .filter(|(near, _)| near.cy() <= bbox.cy())
                .max_by(|a, b| a.0.bottom().total_cmp(&b.0.bottom()).then(a.1.cmp(&b.1)));
            let below = column().min_by(|a, b| a.0.y.total_cmp(&b.0.y));
            match (above, below) {
                (Some((_, rank)), _) => 4 * rank + 2,
                (None, Some((_, rank))) => 4 * rank,
                (None, None) => last,
            }
        })
        .collect();
    let beside: Vec<bool> = nodes
        .iter()
        .map(|node| match node {
            Node::Pane(at, _) => {
                panes[*at].kind == RegionKind::Aside && panes[*at].role(ctx).is_none()
            }
            _ => false,
        })
        .collect();
    let mut nodes: Vec<Option<Node>> = nodes.into_iter().map(Some).collect();
    downward(&boxes, &keys, &beside)
        .into_iter()
        .filter_map(|at| nodes[at].take())
        .collect()
}

/// The reading order by the ranks of the parts, except that a column is read
/// downwards and a note in the margin is read just before the text beside it.
fn downward(boxes: &[Rect], keys: &[u32], beside: &[bool]) -> Vec<usize> {
    let count = boxes.len();
    let column = |a: &Rect, b: &Rect| a.overlap_x(b) > 0.8 * a.w.min(b.w);
    let over = |a: &Rect, b: &Rect| a.cy() < b.cy() && a.overlap_y(b) < 0.2 * a.h.min(b.h);
    // What is read after a part, and how many parts it waits for itself.
    let mut then: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut waits: Vec<usize> = vec![0; count];
    let mut link = |first: usize, second: usize| {
        then[first].push(second);
        waits[second] += 1;
    };
    for first in 0..count {
        for second in 0..count {
            let (a, b) = (&boxes[first], &boxes[second]);
            if column(a, b) && over(a, b) {
                link(first, second);
            }
        }
    }
    let mut keys = keys.to_vec();
    for at in (0..count).filter(|&at| beside[at]) {
        let note = boxes[at];
        let gap = |other: usize| {
            let near = &boxes[other];
            (near.x - note.right()).max(note.x - near.right())
        };
        let Some(text) = (0..count)
            .filter(|&other| !beside[other] && gap(other) >= 0.0)
            .filter(|&other| {
                let spot = note.y + 0.5 * note.h.min(boxes[other].h);
                boxes[other].y <= spot && spot <= boxes[other].bottom()
            })
            .min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
        else {
            continue;
        };
        for other in 0..count {
            let above = column(&boxes[other], &boxes[text]) && over(&boxes[other], &note);
            if other != at && other != text && above {
                link(other, at);
            }
        }
        link(at, text);
        keys[at] = keys[text];
    }
    let mut left: Vec<usize> = (0..count).collect();
    left.sort_by_key(|&at| keys[at]);
    let mut order = Vec::with_capacity(count);
    while !left.is_empty() {
        let ready = left.iter().position(|&at| waits[at] == 0).unwrap_or(0);
        let next = left.remove(ready);
        for &later in &then[next] {
            waits[later] = waits[later].saturating_sub(1);
        }
        order.push(next);
    }
    order
}

fn rank(ctx: &Ctx, panes: &[Pane], node: &Node) -> Option<u32> {
    let place = match node {
        Node::Pane(at, _) => return Some(panes[*at].rank),
        Node::Table(table) => table.bbox,
        Node::Chart(rect, _) | Node::Contents(rect, _) => *rect,
        _ => return None,
    };
    let regions = ctx.page.regions.iter().flatten();
    regions
        .map(|region| (region.bbox.intersection_area(&place), region))
        .filter(|(shared, region)| *shared > 0.5 * region.bbox.area().min(place.area()))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .and_then(|(_, region)| region.order)
}

/// A block of a region.
pub(super) struct Part {
    pub draft: Draft,
    /// What its type alone would make of it.
    pub typed: Role,
    /// The model saw it as one with the part above it.
    pub cut: bool,
}

impl Pane {
    /// The words the region holds bound it more exactly than the model does.
    pub fn bounds(&self, ctx: &Ctx) -> Rect {
        if self.kind.pictorial() || self.words.is_empty() {
            self.drawn
        } else {
            union_all(self.words.iter().map(|&id| ctx.word(id).bbox))
        }
    }

    fn role(&self, ctx: &Ctx) -> Option<Role> {
        use RegionKind::*;
        Some(match self.kind {
            Title | SectionHeader => Role::Heading,
            Caption => Role::Caption,
            Footnote => Role::Footnote,
            PageHeader => Role::Header,
            PageFooter => Role::Footer,
            PageNumber => Role::PageNumber,
            Aside => {
                let (left, right) = (self.drawn.x, ctx.page.width - self.drawn.right());
                if left.min(right) > 0.1 * ctx.page.width {
                    return None;
                }
                Role::Header
            }
            _ => return None,
        })
    }

    /// Whether the file itself sets a block apart from the one above it: a line
    /// broken on purpose or a change of weight. The type of a scan states nothing.
    fn set_apart(ctx: &Ctx, above: &Draft, draft: &Draft) -> bool {
        let mut words = above.words.iter().chain(&draft.words);
        !words.any(|&id| ctx.word(id).ocr_typography())
            && (draft.stacked || above.bold != draft.bold)
    }

    /// The blocks of the region. Running text keeps the items, code and entries
    /// measured in it. Anything else that the model saw as one block is one,
    /// except that a heading may stand in it where the file sets a block apart.
    pub fn blocks(&self, ctx: &Ctx) -> Vec<Part> {
        let drafts = flow_blocks(ctx, &self.words);
        let role = self.role(ctx);
        let of = |role| drafts.iter().filter(move |draft| draft.role == role);
        // One line in the type of a listing does not make a listing of the text.
        let listed: usize = of(Role::Code).map(|draft| draft.words.len()).sum();
        let itemized = role.is_none()
            && (self.kind == RegionKind::DocumentIndex
                || of(Role::ListItem).count() > 1
                || 2 * listed > self.words.len()
                || self.kind == RegionKind::Code && listed > 0);
        let plain = |role: Role| {
            let stray = role == Role::Code && !itemized;
            if role.furniture() || role == Role::Heading || stray {
                Role::Paragraph
            } else {
                role
            }
        };
        let mut parts: Vec<Part> = Vec::new();
        for draft in drafts {
            let typed = draft.role;
            let cut = !itemized && !parts.is_empty();
            let apart = role.is_none() && draft.apart;
            match parts.last_mut() {
                Some(part) if cut && !apart && !Self::set_apart(ctx, &part.draft, &draft) => {
                    if part.typed == Role::Heading {
                        part.typed = typed;
                    }
                    part.draft.join(draft);
                }
                _ => parts.push(Part { draft, typed, cut }),
            }
        }
        // A numbered line in the margin is the heading of the clause beside it.
        if self.kind == RegionKind::Aside && role.is_none() && parts.len() == 1 {
            let words = self.words.iter().min().map(|&id| &ctx.word(id).text);
            let numbered = |text: &String| text.starts_with(|c: char| c.is_ascii_digit());
            if parts[0].typed == Role::ListItem && words.is_some_and(numbered) {
                parts[0].draft.role = Role::Heading;
                return parts;
            }
        }
        for part in &mut parts {
            part.draft.role = role.unwrap_or(plain(part.typed));
        }
        parts
    }
}
