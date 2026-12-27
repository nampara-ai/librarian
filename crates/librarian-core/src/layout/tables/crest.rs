use super::{Ctx, TableCell, TableNode, lines_from, refine, union_all};
use crate::layout::geom::median;

const LINES: usize = 5;

pub(in crate::layout) fn adopt(
    ctx: &Ctx,
    table: &mut TableNode,
    usable: impl Fn(u32) -> bool,
) -> bool {
    if !table.ruled || table.cols < 3 {
        return false;
    }
    let columns = refine::columns_of(table);
    let mut sizes: Vec<f32> = table.words().map(|id| ctx.word(id).size).collect();
    let em = median(&mut sizes).max(1.0);
    let (left, right) = (table.bbox.x - 0.5 * em, table.bbox.right() + 0.5 * em);
    let mut top = table.bbox.y;
    let near: Vec<u32> = (0..ctx.page.words.len() as u32)
        .filter(|&id| {
            let bbox = ctx.word(id).bbox;
            !ctx.word(id).rotated
                && bbox.cy() < top
                && bbox.y > top - 2.0 * LINES as f32 * em
                && bbox.right() > left
                && bbox.x < right
        })
        .collect();
    let mut lines = lines_from(ctx, &near);
    lines.sort_by(|a, b| b.bbox.y.total_cmp(&a.bbox.y));
    let home = |x: f32| {
        columns
            .windows(2)
            .position(|pair| x >= pair[0] && x < pair[1])
            .unwrap_or(if x < columns[0] { 0 } else { columns.len() - 2 })
    };
    let mut taken: Vec<Vec<u32>> = vec![Vec::new(); table.cols as usize];
    for line in lines.iter().take(LINES) {
        let fits = line.words.iter().all(|&id| {
            let bbox = ctx.word(id).bbox;
            let col = home(bbox.cx());
            usable(id)
                && bbox.x >= (columns[col] - 0.25 * em).min(left.max(columns[col] - em))
                && bbox.right() <= columns[col + 1] + 0.25 * em
        }) && line.words.windows(2).all(|pair| {
            let (a, b) = (ctx.word(pair[0]).bbox, ctx.word(pair[1]).bbox);
            home(a.cx()) == home(b.cx()) || b.x - a.right() >= 0.5 * em
        });
        if !fits || top - line.bbox.bottom() > 0.9 * em {
            break;
        }
        top = line.bbox.y;
        for &id in &line.words {
            taken[home(ctx.word(id).bbox.cx())].push(id);
        }
    }
    let named = taken.iter().filter(|words| !words.is_empty()).count();
    if named < 2 || (named + 1) * 3 < columns.len() * 2 {
        return false;
    }
    for cell in &mut table.cells {
        cell.row += 1;
        cell.header = false;
    }
    let floor = table.bbox.y;
    for (col, words) in taken.into_iter().enumerate() {
        let mut lines = lines_from(ctx, &words);
        lines.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
        table.cells.push(TableCell {
            row: 0,
            col: col as u32,
            rowspan: 1,
            colspan: 1,
            header: true,
            words: lines.into_iter().flat_map(|line| line.words).collect(),
            rect: crate::layout::Rect::from_edges(columns[col], top, columns[col + 1], floor),
        });
    }
    table.cells.sort_by_key(|cell| (cell.row, cell.col));
    table.rows += 1;
    table.bbox = union_all(table.cells.iter().map(|cell| cell.rect));
    true
}
