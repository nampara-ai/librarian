//! Text in a drawn or tinted box is read on its own. The box is one block in the
//! order of the page, and no line runs across its edge.
use super::geom::{median, union_all};
use super::regions::{self, Node};
use super::text::{Ctx, lines_from, word_baseline, word_size};
use super::{PageInput, Rect};

/// Strokes of one frame meet within this distance.
const JOINT: f32 = 2.5;

/// Whether strokes along one edge cover it from end to end.
fn edged(strokes: &[(f32, f32, f32)], at: f32, from: f32, to: f32) -> bool {
    let mut pieces: Vec<(f32, f32)> = (strokes.iter())
        .filter(|(place, ..)| (place - at).abs() <= JOINT)
        .map(|(_, start, end)| (*start, *end))
        .collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reached = from + JOINT;
    for (start, end) in pieces {
        if start > reached {
            break;
        }
        reached = reached.max(end + JOINT);
    }
    reached >= to
}

/// Closed frames of four strokes without a line through them.
fn frames(page: &PageInput) -> Vec<Rect> {
    const MOST: usize = 600;
    let thin = |r: &&Rect| r.finite() && (r.h <= 1.5 || r.w <= 1.5);
    let (flat, tall): (Vec<&Rect>, Vec<&Rect>) =
        page.rules.iter().filter(thin).partition(|r| r.w >= r.h);
    if flat.len() > MOST || tall.len() > MOST {
        return Vec::new();
    }
    let flat: Vec<(f32, f32, f32)> = flat.iter().map(|r| (r.cy(), r.x, r.right())).collect();
    let tall: Vec<(f32, f32, f32)> = tall.iter().map(|r| (r.cx(), r.y, r.bottom())).collect();
    let mut found = Vec::new();
    for &(top, left, right) in &flat {
        let mut below: Vec<f32> = (flat.iter())
            .filter(|(y, from, to)| {
                *y > top + 2.0 * JOINT
                    && (from - left).abs() <= JOINT
                    && (to - right).abs() <= JOINT
            })
            .map(|(y, ..)| *y)
            .collect();
        below.sort_by(f32::total_cmp);
        let Some(&bottom) = below.first() else {
            continue;
        };
        let parted = tall.iter().any(|(x, from, to)| {
            *x > left + 2.0 * JOINT
                && *x < right - 2.0 * JOINT
                && *from <= top + JOINT
                && *to >= bottom - JOINT
        });
        if !parted && edged(&tall, left, top, bottom) && edged(&tall, right, top, bottom) {
            found.push(Rect::new(left, top, right - left, bottom - top));
        }
    }
    found
}

/// The boxes of a page whose text is to be read on its own.
fn find(ctx: &Ctx, words: &[u32], atoms: &[Node]) -> Vec<Rect> {
    let page = ctx.page;
    let area = page.width * page.height;
    let size = ctx.stats.body.max(1.0);
    let mut boxes = frames(page);
    // One of several tinted bands is a row or a column of a table.
    let same = |a: f32, b: f32, c: f32, d: f32| (a - b).abs() <= JOINT && (c - d).abs() <= JOINT;
    let fills = &page.fills;
    boxes.extend(fills.iter().filter(|fill| {
        fill.finite()
            && !fills.iter().any(|other| {
                let below = (other.y - fill.bottom()).max(fill.y - other.bottom());
                let beside = (other.x - fill.right()).max(fill.x - other.right());
                same(other.x, fill.x, other.w, fill.w) && other.y != fill.y && below <= 2.0 * size
                    || same(other.y, fill.y, other.h, fill.h)
                        && other.x != fill.x
                        && beside <= 0.5 * size
            })
    }));
    boxes.retain(|b| b.w >= 6.0 * size && b.h >= 2.0 * size && b.area() < 0.6 * area);
    boxes.sort_by(|a, b| b.area().total_cmp(&a.area()));
    boxes.dedup_by(|a, b| a.intersection_area(b) >= 0.95 * a.area().max(b.area()));
    let mut kept: Vec<Rect> = Vec::new();
    for &b in &boxes {
        let nested = |other: &Rect| {
            let shared = other.intersection_area(&b);
            shared <= 0.05 * b.area().min(other.area()) || shared >= 0.95 * b.area()
        };
        // A box that cuts a table or a picture is no container.
        let whole = atoms.iter().all(|atom| {
            let atom = atom.bbox(ctx);
            let shared = atom.intersection_area(&b);
            shared <= 0.05 * atom.area() || shared >= 0.9 * atom.area()
        });
        if whole && kept.iter().all(nested) && holds_text(ctx, words, &b, &boxes) {
            kept.push(b);
        }
    }
    kept
}

/// Whether at least two lines lie in the box, and its edge cuts none. A box whose
/// first line stands beside words to the left that are in no box answers them, as
/// in a form.
fn holds_text(ctx: &Ctx, words: &[u32], b: &Rect, boxes: &[Rect]) -> bool {
    let (inside, outside): (Vec<u32>, Vec<u32>) =
        (words.iter()).partition(|id| b.contains_center(&ctx.word(**id).bbox));
    let Some(first) = inside.first() else {
        return false;
    };
    let base = (inside.iter()).map(|id| word_baseline(ctx.word(*id)));
    let base = base.fold(word_baseline(ctx.word(*first)), f32::min);
    let mut sizes: Vec<f32> = inside.iter().map(|id| word_size(ctx.word(*id))).collect();
    let size = median(&mut sizes).max(1.0);
    let lines = inside
        .iter()
        .any(|id| word_baseline(ctx.word(*id)) - base > 0.8 * size);
    let label = outside.iter().any(|id| {
        let word = ctx.word(*id);
        word.bbox.right() <= b.x + 0.3 * size
            && (word_baseline(word) - base).abs() <= 0.2 * size
            && !boxes.iter().any(|other| other.contains_center(&word.bbox))
    });
    lines
        && !label
        && !outside.is_empty()
        && inside.iter().all(|id| {
            let bbox = ctx.word(*id).bbox;
            bbox.x >= b.x - 0.3 * size
                && bbox.right() <= b.right() + 0.3 * size
                && !outside.iter().any(|other| {
                    let other = ctx.word(*other).bbox;
                    let gap = (other.x - bbox.right()).max(bbox.x - other.right());
                    gap < 0.6 * size && other.overlap_y(&bbox) > 0.6 * bbox.h.min(other.h)
                })
        })
}

/// Whether a line, or a row of a table, runs across the edge of the box. A box
/// around whole rows is a tinted part of the table.
fn mixed(ctx: &Ctx, nodes: &[Node], b: &Rect) -> bool {
    let both = |words: &mut dyn Iterator<Item = u32>| {
        let (mut inside, mut outside) = (false, false);
        for id in words {
            let held = b.contains_center(&ctx.word(id).bbox);
            inside |= held;
            outside |= !held;
        }
        inside && outside
    };
    nodes.iter().any(|node| match node {
        Node::Flow(words) => {
            (lines_from(ctx, words).iter()).any(|line| both(&mut line.words.iter().copied()))
        }
        Node::Table(table) => (0..table.rows).any(|row| {
            let cells = (table.cells.iter()).filter(|cell| cell.row == row);
            both(&mut cells.flat_map(|cell| cell.words.iter().copied()))
        }),
        _ => false,
    })
}

/// Lays out the words of a page. A box that the plain reading mixes with its
/// surroundings is laid out on its own, from the inside out.
pub(super) fn segment(
    ctx: &Ctx,
    words: &[u32],
    atoms: Vec<Node>,
    rules: &[Rect],
    expected: Option<&[f32]>,
) -> Vec<Node> {
    let mut boxes = find(ctx, words, &atoms);
    if boxes.is_empty() {
        return regions::segment(ctx, words, atoms, rules, expected);
    }
    let plain = regions::segment(ctx, words, atoms.clone(), rules, expected);
    boxes.retain(|b| mixed(ctx, &plain, b));
    if boxes.is_empty() {
        return plain;
    }
    let mut words = words.to_vec();
    let mut atoms = atoms;
    // The smallest box comes last and is taken out first.
    for panel in boxes.into_iter().rev() {
        let (inside, outside): (Vec<u32>, Vec<u32>) =
            (words.iter()).partition(|id| panel.contains_center(&ctx.word(**id).bbox));
        let (held, free): (Vec<Node>, Vec<Node>) =
            (atoms.into_iter()).partition(|atom| panel.contains_center(&atom.bbox(ctx)));
        words = outside;
        atoms = free;
        let nodes = regions::segment(ctx, &inside, held, rules, expected);
        let ink = union_all(nodes.iter().map(|node| node.bbox(ctx)));
        atoms.push(Node::Panel(ink, nodes));
    }
    let mut flat = Vec::new();
    let nodes = regions::segment(ctx, &words, atoms, rules, expected);
    unpack(nodes, &mut flat);
    flat
}

fn unpack(nodes: Vec<Node>, flat: &mut Vec<Node>) {
    for node in nodes {
        match node {
            Node::Panel(_, inner) => unpack(inner, flat),
            node => flat.push(node),
        }
    }
}
