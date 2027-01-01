//! A rule underneath a column group can occupy only that group. A
//! page-wide median then puts a wrapped line of a child into its parent.
use super::{Ctx, TableCell, TableNode, lines_from};
use crate::layout::Origin;

struct Split {
    column: usize,
    y: f32,
    upper: Vec<u32>,
    lower: Vec<u32>,
}

fn split(ctx: &Ctx, title: &TableCell, leaves: &[TableCell]) -> Option<Split> {
    if title.colspan < 2 || title.words.len() < 2 {
        return None;
    }
    let lines = lines_from(ctx, &title.words);
    let [above, below] = lines.as_slice() else {
        return None;
    };
    let size = below.size.max(1.);
    let a = title.rect;
    if (above.bbox.cx() - a.cx()).abs() > size
        || above.bbox.bottom() >= below.bbox.y
        || title.words.iter().any(|&i| {
            let w = ctx.word(i);
            w.origin != Origin::Native || w.rotated || w.hidden
        })
    {
        return None;
    }
    // A short underline under the group name is not a cell boundary.
    let mut rules = ctx.page.rules.iter().filter(|r| {
        r.h <= 1.5
            && r.w >= 3. * size
            && (r.x - a.x).abs() <= size
            && (r.right() - a.right()).abs() <= size
            && r.cy() >= above.bbox.bottom()
            && r.cy() <= below.bbox.y
            && r.cy() - above.baseline > 0.25 * size
    });
    let cut = rules.next()?.cy();
    if rules.any(|r| (r.cy() - cut).abs() > 1.) {
        return None;
    }
    if leaves.iter().flat_map(|c| &c.words).any(|&id| {
        let w = ctx.word(id);
        w.origin != Origin::Native || w.hidden || w.rotated || w.bbox.y < cut
    }) {
        return None;
    }
    let j = leaves.iter().position(|c| {
        c.col >= title.col
            && c.col < title.col + title.colspan
            && c.rect.x <= below.bbox.x
            && below.bbox.right() <= c.rect.right()
    })?;
    let leaf = &leaves[j];
    let following = lines_from(ctx, &leaf.words);
    let first = following.first()?;
    let gap = first.baseline - below.baseline;
    if !(0.75 * size..=1.55 * size).contains(&gap)
        || ((first.bbox.x - below.bbox.x).abs() > 0.4 * size
            && (first.bbox.right() - below.bbox.right()).abs() > 0.4 * size)
        || ctx.word(first.words[0]).font != ctx.word(below.words[0]).font
        || above.words.len() + below.words.len() != title.words.len()
        || !below
            .words
            .iter()
            .any(|&i| ctx.word(i).text.contains(char::is_alphabetic))
    {
        return None;
    }
    Some(Split {
        column: j,
        y: cut,
        upper: above.words.clone(),
        lower: below.words.clone(),
    })
}

pub(super) fn separate(ctx: &Ctx, table: &mut TableNode) {
    if table.cols < 3 || table.rows < 3 || ctx.page.rules.is_empty() {
        return;
    }
    let n = table.cells.iter().take_while(|c| c.row == 0).count();
    let (parents, rest) = table.cells.split_at_mut(n);
    let Some(leaves) = rest.get_mut(..table.cols as usize) else {
        return;
    };
    if parents.iter().any(|c| !c.header || c.rowspan != 1)
        || leaves.iter().enumerate().any(|(j, c)| {
            !c.header || c.row != 1 || c.col != j as u32 || c.colspan != 1 || c.rowspan != 1
        })
    {
        return;
    }
    let mut occupied = parents.iter_mut().filter(|c| !c.words.is_empty());
    let (Some(title), None) = (occupied.next(), occupied.next()) else {
        return;
    };
    let Some(Split {
        column: j,
        y: cut,
        upper: above,
        lower: mut below,
    }) = split(ctx, title, leaves)
    else {
        return;
    };
    if parents
        .iter()
        .any(|c| cut <= c.rect.y || cut >= c.rect.bottom())
    {
        return;
    }
    // Every other field above the new edge is empty. Lower words stay
    // inside their original columns, including the unchanged fields.
    for c in parents {
        c.rect.h = cut - c.rect.y;
        if !c.words.is_empty() {
            c.words.clone_from(&above)
        }
    }
    for c in &mut *leaves {
        c.rect.h = c.rect.bottom() - cut;
        c.rect.y = cut;
    }
    below.append(&mut leaves[j].words);
    leaves[j].words = below;
}
