//! A picture beside the text, the edge of a region or a row of dots can part a paragraph
//! between two of its lines. Where the sentence shows that the lower block goes on with
//! the upper one, both are one paragraph again.
use super::blocks::runs_on;
use super::geom::median;
use super::text::{Composed, Ctx, Join, Line, compose, lines_from, sentence_end};
use super::{Element, Evidence, Role};

/// The lower block opens with the next line of the upper one: at the usual step, at the
/// same edge and in the same type, with a small letter, and with a word that had no
/// place above.
fn resumes(ctx: &Ctx, upper: &[Line], lower: &[Line], item: bool) -> bool {
    let (Some(last), Some(next)) = (upper.last(), lower.first()) else {
        return false;
    };
    let pairs = upper.windows(2).chain(lower.windows(2));
    let mut steps: Vec<f32> = pairs.map(|p| p[1].baseline - p[0].baseline).collect();
    if steps.is_empty() {
        return false;
    }
    let usual = median(&mut steps);
    let edge = |lines: &[Line]| {
        let ends = lines.iter().map(|line| line.bbox.right());
        ends.fold(f32::MIN, f32::max)
    };
    // Beside a picture the lines are shorter than below it.
    let right = match upper.len() {
        0..3 => edge(upper).max(edge(lower)),
        _ => edge(upper),
    };
    let size = last.size.max(1.0);
    let inset = (next.bbox.x - last.bbox.x) / size;
    let aligned = match upper.len() {
        1 if item => (-0.5..=4.0).contains(&inset),
        1 => (-4.0..=0.5).contains(&inset),
        _ => inset.abs() <= 0.5,
    };
    aligned
        && last.chars >= 20
        && (next.baseline - last.baseline - usual).abs() <= 0.06 * usual
        && runs_on(ctx, last, next, right)
}

/// Both blocks as one, or nothing. A block that was not composed as plain lines of
/// running text stays as it is.
fn joined(ctx: &Ctx, upper: &Element, lower: &Element) -> Option<[Composed; 3]> {
    let plain =
        |e: &Element| e.evidence == Evidence::Layout && !e.words.is_empty() && e.cells.is_empty();
    if !matches!(upper.role, Role::Paragraph | Role::ListItem)
        || lower.role != Role::Paragraph
        || !plain(upper)
        || !plain(lower)
        || !lower.text.starts_with(char::is_lowercase)
        || sentence_end(&upper.text)
    {
        return None;
    }
    let (above, below) = (lines_from(ctx, &upper.words), lines_from(ctx, &lower.words));
    if !resumes(ctx, &above, &below, upper.role == Role::ListItem) {
        return None;
    }
    let one = |lines: &[&Line]| compose(ctx, lines, Join::Flow);
    let above: Vec<&Line> = above.iter().collect();
    let below: Vec<&Line> = below.iter().collect();
    let parts = [one(&above), one(&below), one(&[above, below].concat())];
    (parts[0].text == upper.text && parts[1].text == lower.text).then_some(parts)
}

/// Joins such blocks and returns how many more hyphens were removed and kept.
pub(super) fn join(ctx: &Ctx, elements: &mut Vec<Element>, flows: &mut Vec<u32>) -> [u32; 2] {
    let (mut at, mut hyphens) = (0, [0; 2]);
    while at < elements.len() {
        // The picture beside the text comes between the two in the order of reading.
        let next = (at + 1..elements.len())
            .find(|&i| elements[i].role != Role::Picture || !elements[i].words.is_empty());
        let Some((next, [above, below, whole])) =
            next.and_then(|next| Some((next, joined(ctx, &elements[at], &elements[next])?)))
        else {
            at += 1;
            continue;
        };
        hyphens[0] += whole.hyphens_removed - above.hyphens_removed - below.hyphens_removed;
        hyphens[1] += whole.hyphens_kept - above.hyphens_kept - below.hyphens_kept;
        let lower = elements.remove(next);
        flows.remove(next);
        let upper = &mut elements[at];
        upper.text = whole.text;
        upper.spans = whole.spans;
        upper.bbox = upper.bbox.union(&lower.bbox);
        upper.words.extend(lower.words);
        upper.bold &= lower.bold;
    }
    hyphens
}
