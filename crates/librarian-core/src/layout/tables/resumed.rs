//! One statement kept by the file as two tables. The second has no names for its
//! columns, so that its amounts are under no year: "LIABILITIES" below the
//! assets of a balance sheet.
use super::TableNode;
use crate::layout::geom::median;
use crate::layout::text::Ctx;

/// A blank row between the two parts is this high at most, in type sizes.
const GAP: f32 = 3.0;

fn figure(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    digits > 0 && digits >= 2 * letters
}

struct Columns {
    /// The right edge of the figures of each column but the first.
    edges: Vec<Option<f32>>,
    /// The left edge of the first column.
    left: f32,
    size: f32,
    named: bool,
}

fn columns(ctx: &Ctx, table: &TableNode) -> Option<Columns> {
    let text = |words: &[u32]| -> String {
        let words = words.iter().map(|id| ctx.word(*id).text.as_str());
        words.collect()
    };
    let mut rights: Vec<Vec<f32>> = vec![Vec::new(); table.cols as usize];
    let (mut lefts, mut sizes) = (Vec::new(), Vec::new());
    for cell in table.cells.iter().filter(|cell| !cell.words.is_empty()) {
        let words = || cell.words.iter().map(|id| ctx.word(*id));
        sizes.extend(words().map(|word| word.size));
        if cell.col == 0 {
            lefts.extend(words().map(|word| word.bbox.x).reduce(f32::min));
        } else if cell.colspan == 1 && figure(&text(&cell.words)) {
            let right = words().map(|word| word.bbox.right()).reduce(f32::max);
            rights[cell.col as usize].extend(right);
        }
    }
    let filled = table.cells.iter().filter(|cell| !cell.words.is_empty());
    let first = filled.map(|cell| cell.row).min()?;
    let top = |cell: &&super::TableCell| cell.row == first && cell.col > 0;
    let mut heads = table.cells.iter().filter(top).map(|cell| text(&cell.words));
    let named = heads.any(|head| !head.is_empty() && !figure(&head));
    let left = lefts.into_iter().reduce(f32::min)?;
    let edges = rights.iter_mut().skip(1);
    Some(Columns {
        edges: edges
            .map(|rights| (!rights.is_empty()).then(|| median(rights)))
            .collect(),
        left,
        size: median(&mut sizes).max(1.0),
        named,
    })
}

/// Adds the second table to the first when it goes on under the same columns.
pub(crate) fn resume(ctx: &Ctx, above: &mut TableNode, below: &mut TableNode) -> bool {
    let gap = below.bbox.y - above.bbox.bottom();
    // A table of the layout model is no evidence of its own columns; one that
    // the author declared is.
    let guessed = |table: &TableNode| {
        table.modelled && !(table.words()).any(|id| crate::layout::tags::celled(ctx.page, id))
    };
    if above.cols != below.cols || above.cols < 3 || guessed(above) || guessed(below) {
        return false;
    }
    let (Some(one), Some(two)) = (columns(ctx, above), columns(ctx, below)) else {
        return false;
    };
    let size = one.size;
    let both = one.edges.iter().zip(&two.edges);
    let pairs: Vec<(f32, f32)> = both.filter_map(|(a, b)| a.zip(*b)).collect();
    let goes_on = one.named
        && !two.named
        && (-size..=GAP * size).contains(&gap)
        && (two.size - size).abs() <= 0.1 * size
        && (two.left - one.left).abs() <= size
        && !pairs.is_empty()
        && pairs.iter().all(|(a, b)| (a - b).abs() <= 0.5 * size);
    if !goes_on {
        return false;
    }
    for mut cell in below.cells.drain(..) {
        cell.row += above.rows;
        cell.header = false;
        above.cells.push(cell);
    }
    above.rows += below.rows;
    above.bbox = above.bbox.union(&below.bbox);
    above.confidence = above.confidence.min(below.confidence);
    above.ruled &= below.ruled;
    true
}
