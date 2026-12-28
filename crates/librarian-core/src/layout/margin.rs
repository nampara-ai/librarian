//! The head and the foot of a page: a line or two set apart from the body by a
//! wide blank. They span the columns, so that neither belongs into the text of
//! one of them.
use super::geom::{median, union_all};
use super::regions::Node;
use super::text::Ctx;

/// Head and foot lie in the outer parts of a page of this share.
const HEAD: f32 = 0.1;
const FOOT: f32 = 0.88;
/// The blank between them and the body, in type sizes.
const BLANK: f32 = 1.8;

/// A stretch of the page from top to bottom that no blank divides.
struct Band {
    top: f32,
    bottom: f32,
    /// `None` when a picture, a chart or a table takes part.
    words: Option<Vec<u32>>,
}

/// The page from its upper edge downwards, or from its lower edge upwards with
/// the distances turned round.
fn bands(ctx: &Ctx, words: &[u32], atoms: &[Node], foot: bool) -> Vec<Band> {
    let turned = |top: f32, bottom: f32| if foot { (-bottom, -top) } else { (top, bottom) };
    let mut parts: Vec<(f32, f32, Option<u32>)> = Vec::new();
    for id in words {
        let b = &ctx.word(*id).bbox;
        let (top, bottom) = turned(b.y, b.bottom());
        parts.push((top, bottom, Some(*id)));
    }
    for atom in atoms {
        let b = atom.bbox(ctx);
        let (top, bottom) = turned(b.y, b.bottom());
        parts.push((top, bottom, None));
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bands: Vec<Band> = Vec::new();
    for (top, bottom, id) in parts {
        if let Some(band) = bands.last_mut()
            && top < band.bottom - 0.15 * (bottom - top)
        {
            band.bottom = band.bottom.max(bottom);
            band.words = band.words.take().zip(id).map(|(mut words, id)| {
                words.push(id);
                words
            });
            continue;
        }
        // The body need not be known in full.
        if bands.len() == 5 {
            break;
        }
        bands.push(Band {
            top,
            bottom,
            words: id.map(|id| vec![id]),
        });
    }
    bands
}

fn number(text: &str) -> bool {
    let text = text.trim_matches(['.', '-', '–', '|']);
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// The words of the head or the foot of a page. Nothing is returned when the
/// blank is no wider than others nearby, as between the rows of a table, or when
/// the line looks like the text next to it and holds no number.
pub(super) fn row(ctx: &Ctx, words: &[u32], atoms: &[Node], foot: bool) -> Vec<u32> {
    if words.len() < 20 {
        return Vec::new();
    }
    let edge = if foot { -FOOT } else { HEAD } * ctx.page.height;
    let body = ctx.stats.body.max(1.0);
    let size =
        |ids: &[u32]| median(&mut ids.iter().map(|id| ctx.word(*id).size).collect::<Vec<_>>());
    let bands = bands(ctx, words, atoms, foot);
    let mut taken: Vec<u32> = Vec::new();
    for near in bands.windows(3).take(2) {
        let Some(line) = &near[0].words else { break };
        taken.extend(line);
        let em = size(line);
        let numbers = taken
            .iter()
            .filter(|id| number(&ctx.word(**id).text))
            .count();
        if near[0].bottom > edge
            || near[0].bottom - near[0].top > 2.0 * em
            || (em > 1.15 * body && numbers < taken.len())
        {
            break;
        }
        let blank = near[1].top - near[0].bottom;
        if blank < BLANK * em {
            continue;
        }
        let single = near[1].bottom - near[1].top <= 1.6 * em;
        if single && blank < 1.5 * (near[2].top - near[1].bottom) {
            break;
        }
        let area = union_all(taken.iter().map(|id| ctx.word(*id).bbox));
        let mut beside: Vec<u32> = words
            .iter()
            .copied()
            .filter(|id| !taken.contains(id) && ctx.word(*id).bbox.overlap_x(&area) > 0.0)
            .collect();
        beside.sort_by(|a, b| {
            let (a, b) = (ctx.word(*a).bbox.y, ctx.word(*b).bbox.y);
            if foot {
                b.total_cmp(&a)
            } else {
                a.total_cmp(&b)
            }
        });
        beside.truncate(12);
        let alike = |id: &&u32| {
            let word = ctx.word(**id);
            beside.iter().any(|other| {
                let other = ctx.word(*other);
                other.font == word.font && (other.size - word.size).abs() < 0.1
            })
        };
        if numbers == 0 && 2 * taken.iter().filter(alike).count() > taken.len() {
            break;
        }
        return taken;
    }
    Vec::new()
}

/// Puts the head before all other nodes of the page or the foot behind them. A
/// column that spans the line keeps it as its own.
pub(super) fn place(ctx: &Ctx, nodes: &mut Vec<Node>, mut line: Vec<u32>, foot: bool) {
    if line.is_empty() {
        return;
    }
    let area = union_all(line.iter().map(|id| ctx.word(*id).bbox));
    let next = if foot {
        nodes.last_mut()
    } else {
        nodes.first_mut()
    };
    if let Some(node) = next
        && node.bbox(ctx).overlap_x(&area) > 0.9 * area.w
        && let Node::Flow(words) = node
    {
        words.append(&mut line);
        return;
    }
    line.sort_by(|a, b| ctx.word(*a).bbox.x.total_cmp(&ctx.word(*b).bbox.x));
    let mut parts: Vec<Vec<u32>> = Vec::new();
    let mut right = f32::MIN;
    for id in line {
        let word = ctx.word(id);
        match parts.last_mut() {
            Some(part) if word.bbox.x - right <= 1.5 * word.size => part.push(id),
            _ => parts.push(vec![id]),
        }
        right = right.max(word.bbox.right());
    }
    let at = if foot { nodes.len() } else { 0 };
    nodes.splice(at..at, parts.into_iter().map(Node::Flow));
}
