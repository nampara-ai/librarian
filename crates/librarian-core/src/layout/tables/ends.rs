use super::{Ctx, TableCell, TableNode, lines_from, refine};
use crate::layout::Rect;
use crate::layout::geom::{cluster, median};
use crate::layout::text::Line;

const ROWS: u32 = 3;

struct Sides {
    edges: Vec<f32>,
    starts: Vec<f32>,
    em: f32,
}

impl Sides {
    fn of(ctx: &Ctx, table: &TableNode) -> Option<Self> {
        let edges = refine::columns_of(table);
        let mut sizes: Vec<f32> = table.words().map(|id| ctx.word(id).size).collect();
        let em = median(&mut sizes).max(1.0);
        let starts = (0..table.cols)
            .map(|col| {
                let firsts: Vec<f32> = table
                    .cells
                    .iter()
                    .filter(|cell| cell.col == col && cell.colspan == 1)
                    .flat_map(|cell| lines_from(ctx, &cell.words))
                    .map(|line| line.bbox.x)
                    .collect();
                let count = firsts.len();
                cluster(firsts, 0.3 * em)
                    .into_iter()
                    .filter(|(_, own)| 2 * own >= count)
                    .map(|(at, _)| at)
                    .next()
            })
            .collect::<Option<Vec<f32>>>()?;
        Some(Self { edges, starts, em })
    }

    fn home(&self, x: f32) -> usize {
        let inner = &self.edges[1..self.edges.len() - 1];
        inner.iter().filter(|edge| x >= **edge).count()
    }

    fn held(&self, ctx: &Ctx, line: &Line) -> Option<Vec<usize>> {
        let mut cols: Vec<usize> = Vec::new();
        for &id in &line.words {
            let bbox = ctx.word(id).bbox;
            let col = self.home(bbox.cx());
            if bbox.right() > self.edges[col + 1] + 0.25 * self.em
                || bbox.x < self.starts[col] - 0.4 * self.em
            {
                return None;
            }
            if cols.last() != Some(&col) {
                let indent = bbox.x - self.starts[col];
                if indent > 3.0 * self.em {
                    return None;
                }
                cols.push(col);
            }
        }
        Some(cols)
    }
}

fn separated(ctx: &Ctx, table: &TableNode) -> bool {
    let mut spans = vec![(f32::MAX, f32::MIN); table.rows as usize];
    for cell in table.cells.iter().filter(|cell| cell.rowspan == 1) {
        for id in &cell.words {
            let bbox = ctx.word(*id).bbox;
            let span = &mut spans[cell.row as usize];
            *span = (span.0.min(bbox.y), span.1.max(bbox.bottom()));
        }
    }
    let pairs = spans.windows(2).filter(|pair| {
        let (above, below) = (pair[0].1 - 1.5, pair[1].0 + 1.5);
        ruled(ctx, table.bbox.x, table.bbox.right(), above, below)
    });
    2 * pairs.count() >= table.rows as usize - 1
}

fn ruled(ctx: &Ctx, left: f32, right: f32, top: f32, foot: f32) -> bool {
    ctx.page.rules.iter().any(|rule| {
        rule.h <= 1.5
            && rule.cy() >= top
            && rule.cy() <= foot
            && rule.w >= 0.15 * (right - left)
            && rule.x < right
            && rule.right() > left
    })
}

pub(in crate::layout) fn resume(ctx: &Ctx, table: &mut TableNode, usable: impl Fn(u32) -> bool) {
    if table.rows < ROWS || table.cols < 2 {
        return;
    }
    let Some(sides) = Sides::of(ctx, table) else {
        return;
    };
    let whole = separated(ctx, table);
    for below in [true, false] {
        let em = sides.em;
        let edge = if below {
            table.bbox.bottom()
        } else {
            table.bbox.y
        };
        let near: Vec<u32> = (0..ctx.page.words.len() as u32)
            .filter(|&id| {
                let bbox = ctx.word(id).bbox;
                !ctx.word(id).rotated
                    && (bbox.cy() > edge) == below
                    && bbox.right() > table.bbox.x - em
                    && bbox.x < table.bbox.right() + em
            })
            .collect();
        let mut lines = lines_from(ctx, &near);
        lines.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
        if !below {
            lines.reverse();
        }
        let mut reach = edge;
        let mut found: Vec<(Line, Vec<usize>)> = Vec::new();
        let mut attached = false;
        for line in lines {
            let gap = if below {
                line.bbox.y - reach
            } else {
                reach - line.bbox.bottom()
            };
            if gap > 1.5 * em {
                break;
            }
            let cols = sides
                .held(ctx, &line)
                .filter(|_| line.words.iter().all(|&id| usable(id)));
            let Some(cols) = cols else {
                attached = gap < 0.8 * em;
                break;
            };
            reach = if below {
                line.bbox.bottom()
            } else {
                line.bbox.y
            };
            found.push((line, cols));
        }
        if attached {
            continue;
        }
        while found.last().is_some_and(|(_, cols)| cols[..] == [0]) {
            found.pop();
        }
        if found.is_empty() {
            continue;
        }
        if !below {
            found.reverse();
        }
        let opens = |cols: &[usize]| cols[0] == 0 && cols.len() > 1;
        let mut groups: Vec<Vec<Line>> = Vec::new();
        let named = found.iter().any(|(_, cols)| cols[0] == 0);
        let first = &found[0].0.bbox;
        let joins = below
            && !opens(&found[0].1)
            && !ruled(
                ctx,
                table.bbox.x,
                table.bbox.right(),
                edge - 1.5,
                first.y + 1.5,
            );
        if !named && below && !joins {
            continue;
        }
        for (line, cols) in found {
            match groups.last_mut() {
                Some(group) if whole || !opens(&cols) => group.push(line),
                _ => groups.push(vec![line]),
            }
        }
        let top = groups[0][0].bbox.y;
        let foot = groups[groups.len() - 1]
            .iter()
            .map(|l| l.bbox.bottom())
            .fold(edge, f32::max);
        let split = |group: Vec<Line>| {
            let mut taken: Vec<Vec<u32>> = vec![Vec::new(); table.cols as usize];
            for id in group.into_iter().flat_map(|line| line.words) {
                taken[sides.home(ctx.word(id).bbox.cx())].push(id);
            }
            taken
        };
        let mut fresh: Vec<Vec<Vec<u32>>> = groups.into_iter().map(split).collect();
        if joins {
            let last = table.rows - 1;
            for (col, words) in fresh.remove(0).into_iter().enumerate() {
                let own = table
                    .cells
                    .iter_mut()
                    .find(|cell| cell.row == last && cell.col == col as u32);
                match own {
                    Some(cell) => cell.words.extend(words),
                    None if words.is_empty() => {}
                    None => table.cells.push(TableCell {
                        row: last,
                        col: col as u32,
                        rowspan: 1,
                        colspan: 1,
                        header: false,
                        words,
                        rect: Rect::from_edges(sides.edges[col], edge, sides.edges[col + 1], foot),
                    }),
                }
            }
        }
        let added = fresh.len() as u32;
        let base = if below {
            table.rows
        } else {
            table.cells.iter_mut().for_each(|cell| cell.row += added);
            0
        };
        for (row, taken) in fresh.into_iter().enumerate() {
            for (col, words) in taken.into_iter().enumerate() {
                table.cells.push(TableCell {
                    row: base + row as u32,
                    col: col as u32,
                    rowspan: 1,
                    colspan: 1,
                    header: false,
                    rect: if words.is_empty() {
                        Rect::from_edges(
                            sides.edges[col],
                            top.min(edge),
                            sides.edges[col + 1],
                            foot,
                        )
                    } else {
                        crate::layout::geom::union_all(words.iter().map(|&id| ctx.word(id).bbox))
                    },
                    words,
                });
            }
        }
        table.rows += added;
        table.bbox = Rect::from_edges(
            table.bbox.x,
            top.min(table.bbox.y),
            table.bbox.right(),
            foot.max(table.bbox.bottom()),
        );
        table.cells.sort_by_key(|cell| (cell.row, cell.col));
    }
}
