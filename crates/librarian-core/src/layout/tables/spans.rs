//! Group names of a heading that were read over too few columns. The page
//! shows how far a name reaches: by a line drawn under it, or by its place in
//! the middle of its columns. A row is divided again only if its names cover
//! the columns in exactly one way.
use super::super::geom::union_all;
use super::super::text::{Ctx, Line, lines_from};
use super::{Rect, TableCell, TableNode, split_line};

/// The widest heading and the most columns that are examined.
const DEEPEST: u32 = 8;
const WIDEST: u32 = 60;

struct Columns {
    /// The name printed over each column, and the ink of its entries.
    names: Vec<Option<Rect>>,
    entries: Vec<Option<Rect>>,
    texts: Vec<String>,
    /// The names of lower lines that stand over a part of the columns.
    groups: Vec<(usize, usize, Rect)>,
}

pub(in crate::layout) fn spread(ctx: &Ctx, table: &mut TableNode) {
    if table.modelled || !(3..=WIDEST).contains(&table.cols) {
        return;
    }
    let heading = |row: u32| {
        let mut cells = table.cells.iter().filter(|c| c.row == row).peekable();
        cells.peek().is_some() && cells.all(|c| c.header)
    };
    let depth = (0..table.rows.min(DEEPEST + 1))
        .take_while(|&r| heading(r))
        .count() as u32;
    if !(2..=DEEPEST).contains(&depth) {
        return;
    }
    for row in (0..depth - 1).rev() {
        if let Some(cells) = divided(ctx, table, row, depth) {
            let from = table.cells.partition_point(|c| c.row < row);
            let to = table.cells.partition_point(|c| c.row <= row);
            table.cells.splice(from..to, cells);
        }
    }
}

fn ink(ctx: &Ctx, words: &[u32]) -> Rect {
    union_all(words.iter().map(|&id| ctx.word(id).bbox))
}

fn columns(ctx: &Ctx, table: &TableNode, row: u32, depth: u32) -> Columns {
    let width = table.cols as usize;
    let mut found = Columns {
        names: vec![None; width],
        entries: vec![None; width],
        texts: vec![String::new(); width],
        groups: Vec::new(),
    };
    for cell in table.cells.iter().filter(|c| c.row > row) {
        if cell.words.is_empty() {
            continue;
        }
        let col = cell.col as usize;
        let bbox = ink(ctx, &cell.words);
        let last = (cell.col + cell.colspan) as usize - 1;
        if last > col {
            let part = col > 1 || last + 1 < width;
            if cell.row < depth && part && !unit(ctx, &cell.words) {
                found.groups.push((col, last, bbox));
            }
            continue;
        }
        if cell.row >= depth {
            let held = &mut found.entries[col];
            *held = Some(held.map_or(bbox, |b| b.union(&bbox)));
        } else {
            // The lowest name counts; a unit in brackets under it does not.
            if found.names[col].is_none() || !unit(ctx, &cell.words) {
                let text = |id: &u32| ctx.word(*id).text.as_str();
                let text: Vec<&str> = cell.words.iter().map(text).collect();
                found.names[col] = Some(bbox);
                found.texts[col] = text.join(" ");
            }
        }
    }
    found
}

fn unit(ctx: &Ctx, words: &[u32]) -> bool {
    let first = words.first().map(|&id| ctx.word(id).text.as_str());
    first.is_some_and(|t| t.starts_with('('))
}

fn divided(ctx: &Ctx, table: &TableNode, row: u32, depth: u32) -> Option<Vec<TableCell>> {
    let width = table.cols as usize;
    let held: Vec<&TableCell> = table.cells.iter().filter(|c| c.row == row).collect();
    if held.first()?.col != 0 || held[0].colspan != 1 {
        return None;
    }
    // Columns that a taller cell holds stay as they are.
    let mut open = vec![true; width];
    open[0] = false;
    for cell in table.cells.iter().filter(|c| c.row <= row) {
        if cell.row + cell.rowspan > row + u32::from(cell.row == row) {
            for col in cell.col..(cell.col + cell.colspan).min(table.cols) {
                open[col as usize] = false;
            }
        }
    }
    let ids: Vec<u32> = held
        .iter()
        .filter(|c| open[c.col as usize])
        .flat_map(|c| c.words.iter().copied())
        .collect();
    if !(1..=240).contains(&ids.len()) || ids.iter().any(|&id| ctx.word(id).rotated) {
        return None;
    }
    let lines = lines_from(ctx, &ids);
    let [line] = lines.as_slice() else {
        return None;
    };
    let names = split_line(ctx, line, 1.0);
    let below = columns(ctx, table, row, depth);
    if settled(&names, &held, &below, &open) {
        return None;
    }
    let choices: Vec<Vec<(usize, usize)>> = names
        .iter()
        .map(|name| reaches(ctx, name, &names, &below, &open))
        .collect();
    let mut ways = Vec::new();
    cover(&choices, &open, 1, &mut Vec::new(), &mut ways);
    let way = match ways.as_slice() {
        [way] => way.clone(),
        [] => alone(&choices)?,
        _ => return None,
    };
    let same = names.iter().zip(&way).all(|(name, &(a, b))| {
        held.iter().any(|c| {
            (c.col as usize, c.colspan as usize) == (a, b - a + 1)
                && c.words.len() == name.words.len()
        })
    });
    let mut chosen = names.iter().zip(&way);
    if same || chosen.any(|(name, &reach)| two(ctx, name, reach, &held, &below)) {
        return None;
    }
    let mut cells: Vec<TableCell> = held
        .iter()
        .filter(|c| !open[c.col as usize])
        .map(|c| (*c).clone())
        .collect();
    cells.extend(names.iter().zip(&way).map(|(name, &(a, b))| TableCell {
        row,
        col: a as u32,
        rowspan: 1,
        colspan: (b - a + 1) as u32,
        header: true,
        words: name.words.clone(),
        rect: name.bbox,
    }));
    let taken = |col: usize| way.iter().any(|&(a, b)| (a..=b).contains(&col));
    cells.extend(
        (1..width)
            .filter(|&col| open[col] && !taken(col))
            .map(|col| TableCell {
                row,
                col: col as u32,
                rowspan: 1,
                colspan: 1,
                header: true,
                words: Vec::new(),
                rect: Rect::default(),
            }),
    );
    cells.sort_by_key(|c| c.col);
    Some(cells)
}

/// Are the words of a phrase one name for each of its columns, every one over
/// the middle of its column and with more than a word space between them?
fn two(
    ctx: &Ctx,
    name: &Line,
    (a, b): (usize, usize),
    held: &[&TableCell],
    below: &Columns,
) -> bool {
    let parts: Vec<&&TableCell> = held
        .iter()
        .filter(|c| c.words.iter().any(|id| name.words.contains(id)))
        .collect();
    let place = |c: &TableCell| below.names[c.col as usize].or(below.entries[c.col as usize]);
    parts.len() > 1
        && parts.len() == b - a + 1
        && parts.windows(2).all(|pair| {
            let (Some(left), Some(right)) = (place(pair[0]), place(pair[1])) else {
                return false;
            };
            let near = 0.25 * (right.cx() - left.cx());
            let (one, other) = (ink(ctx, &pair[0].words), ink(ctx, &pair[1].words));
            pair.iter().all(|c| c.colspan == 1)
                && other.x - one.right() > 0.6 * name.size
                && (one.cx() - left.cx()).abs() <= near
                && (other.cx() - right.cx()).abs() <= near
        })
}

/// Several names that already share all open columns between them, each within
/// its own.
fn settled(names: &[Line], held: &[&TableCell], below: &Columns, open: &[bool]) -> bool {
    let reach = |name: &Line| {
        let cell = held
            .iter()
            .find(|c| c.colspan > 1 && same_words(&c.words, &name.words))?;
        let (a, b) = (cell.col as usize, (cell.col + cell.colspan) as usize - 1);
        let place = |col: usize| {
            let (name, entries) = (below.names[col], below.entries[col]);
            name.map(|n| entries.map_or(n, |e| n.union(&e))).or(entries)
        };
        let (left, right, size) = (place(a)?, place(b)?, name.size.max(1.0));
        let within = name.bbox.x > left.x - size && name.bbox.right() < right.right() + size;
        within.then_some((a, b))
    };
    let mut free = open.to_vec();
    for name in names {
        let Some((a, b)) = reach(name) else {
            return false;
        };
        free[a..=b].fill(false);
    }
    names.len() > 1 && !free.contains(&true)
}

/// Columns without a name in this row are left over. Then every name must have
/// one reach only.
fn alone(choices: &[Vec<(usize, usize)>]) -> Option<Vec<(usize, usize)>> {
    let mut way: Vec<(usize, usize)> = Vec::new();
    for reaches in choices {
        let [reach] = reaches.as_slice() else {
            return None;
        };
        if way.last().is_some_and(|last| last.1 >= reach.0) {
            return None;
        }
        way.push(*reach);
    }
    Some(way)
}

/// Every way to give each name in turn one of its reaches so that no open
/// column is left over. Two ways are enough to refuse.
fn cover(
    choices: &[Vec<(usize, usize)>],
    open: &[bool],
    from: usize,
    path: &mut Vec<(usize, usize)>,
    ways: &mut Vec<Vec<(usize, usize)>>,
) {
    let next = (from..open.len()).find(|&col| open[col]);
    let (Some(reaches), Some(next)) = (choices.get(path.len()), next) else {
        if path.len() == choices.len() && next.is_none() {
            ways.push(path.clone());
        }
        return;
    };
    for &(a, b) in reaches.iter().filter(|r| r.0 == next) {
        if ways.len() > 1 {
            return;
        }
        path.push((a, b));
        cover(choices, open, b + 1, path, ways);
        path.pop();
    }
}

/// The columns that a name may stand for: one alone, or several with a sign on
/// the page that the name belongs to all of them.
fn reaches(
    ctx: &Ctx,
    name: &Line,
    all: &[Line],
    below: &Columns,
    open: &[bool],
) -> Vec<(usize, usize)> {
    let width = open.len();
    if let Some(reach) = underlined(ctx, name, all, below, open) {
        return vec![reach];
    }
    let mut found = Vec::new();
    // One column alone is the one under the middle of the name, or one whose
    // entries the name reaches.
    let x = name.bbox.cx();
    let under = |col: usize| {
        let mut places = [below.names[col], below.entries[col]].into_iter().flatten();
        places.any(|r| r.x <= x && x <= r.right())
    };
    let clear = (1..width).any(|col| open[col] && under(col));
    // A name does not cut through a group of the lines below.
    let whole = |a: usize, b: usize| {
        let mut groups = below.groups.iter();
        groups.all(|&(from, to, _)| to < a || b < from || a <= from && to <= b)
    };
    for a in (1..width).filter(|&a| open[a]) {
        for (b, _) in open
            .iter()
            .enumerate()
            .skip(a)
            .take_while(|(_, free)| **free)
        {
            if !whole(a, b) {
                continue;
            }
            if a == b {
                let over = |r: Option<Rect>| r.is_some_and(|r| name.bbox.overlap_x(&r) > 0.0);
                if under(a) || over(below.entries[a]) || !clear && over(below.names[a]) {
                    found.push((a, b));
                }
            } else if centered(name, below, a, b) && shared(ctx, name, below, a, b) {
                found.push((a, b));
            }
        }
    }
    found
}

/// A continuous line directly under a name, over several columns and not over
/// the row labels.
fn underlined(
    ctx: &Ctx,
    name: &Line,
    all: &[Line],
    below: &Columns,
    open: &[bool],
) -> Option<(usize, usize)> {
    let size = name.size.max(1.0);
    let under = |r: &&Rect| {
        r.w > 4.0 * r.h
            && r.h < 0.25 * size
            && r.y > name.bbox.bottom() - 0.35 * size
            && r.y < name.bbox.bottom() + 0.9 * size
    };
    let page = ctx.page;
    let mut pieces: Vec<Rect> = page
        .rules
        .iter()
        .chain(&page.fills)
        .filter(under)
        .copied()
        .collect();
    pieces.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut lines: Vec<(f32, f32)> = Vec::new();
    for piece in pieces {
        match lines.last_mut() {
            Some((_, end)) if piece.x <= *end + 0.1 * size => *end = end.max(piece.right()),
            _ => lines.push((piece.x, piece.right())),
        }
    }
    let (from, to) = lines
        .into_iter()
        .find(|&(from, to)| from <= name.bbox.cx() && name.bbox.cx() <= to)?;
    let alone =
        |other: &Line| other.words == name.words || other.bbox.right() < from || other.bbox.x > to;
    let inside = |col: usize| {
        let name = below.names[col].or(below.entries[col]);
        name.is_some_and(|b| b.cx() > from && b.cx() < to)
    };
    let mut held = (1..open.len()).filter(|&col| inside(col));
    let (a, b) = (held.next()?, held.next_back()?);
    let labels = below.entries[0].or(below.names[0]);
    (a < b
        && (a..=b).all(|col| open[col])
        && (from + to - 2.0 * name.bbox.cx()).abs() <= 0.24 * (to - from)
        && all.iter().all(alone)
        && labels.is_none_or(|l| l.right() <= from + size))
    .then_some((a, b))
}

fn same_words(a: &[u32], b: &[u32]) -> bool {
    a.len() == b.len() && a.iter().all(|id| b.contains(id))
}

/// Does a name stand in the middle of columns `a` to `b`, and not reach
/// beyond them?
fn centered(name: &Line, below: &Columns, a: usize, b: usize) -> bool {
    let place = |col: usize| below.names[col].or(below.entries[col]);
    let (Some(left), Some(right)) = (place(a), place(b)) else {
        return false;
    };
    let pitch = (right.cx() - left.cx()) / (b - a) as f32;
    let near = |x: f32| (name.bbox.cx() - x).abs() <= 0.18 * pitch;
    let middle = near((left.cx() + right.cx()) / 2.0)
        || near((left.x + right.right()) / 2.0)
        || matches!((below.entries[a], below.entries[b]), (Some(p), Some(q))
            if near((p.x + q.right()) / 2.0));
    middle
        && name.bbox.x >= left.cx() - pitch / 2.0
        && name.bbox.right() <= right.cx() + pitch / 2.0
}

/// Is a name in the middle of columns `a` to `b` more than the name of the
/// column under it?
fn shared(ctx: &Ctx, name: &Line, below: &Columns, a: usize, b: usize) -> bool {
    let size = name.size.max(1.0);
    let Some(names) = below.names[a..=b]
        .iter()
        .copied()
        .collect::<Option<Vec<Rect>>>()
    else {
        return false;
    };
    // It stands between two names or two groups.
    let x = name.bbox.cx();
    let apart =
        |left: &Rect, right: &Rect| x > left.right() + 0.3 * size && x < right.x - 0.3 * size;
    let inside = |g: &&(usize, usize, Rect)| a <= g.0 && g.1 <= b;
    let groups: Vec<Rect> = below.groups.iter().filter(inside).map(|g| g.2).collect();
    let between = names.windows(2).any(|p| apart(&p[0], &p[1]))
        || groups.windows(2).any(|p| apart(&p[0], &p[1]));
    // It reaches into the neighbors of the column in the middle.
    let nearest = |i: &usize, j: &usize| {
        let off = |k: usize| (names[k].cx() - x).abs();
        off(*i).total_cmp(&off(*j))
    };
    let mid = (0..names.len()).min_by(nearest).unwrap_or(0);
    let wide = mid > 0 && name.bbox.x < (names[mid - 1].right() + names[mid].x) / 2.0
        || mid + 1 < names.len()
            && name.bbox.right() > (names[mid].right() + names[mid + 1].x) / 2.0;
    // The same names in the same order stand beside them.
    let (n, texts) = (b - a + 1, &below.texts);
    let again = |from: usize| texts.get(from..from + n) == Some(&texts[a..=b]);
    let series =
        (0..n).any(|i| texts[a + i] != texts[a]) && (again(b + 1) || a >= n && again(a - n));
    // It names a time, and the columns under it are years or days.
    let time = name.words.iter().any(|&id| period(&ctx.word(id).text));
    let dated = below.texts[a..=b].iter().all(|t| year(t));
    between || wide || series || time && dated
}

/// A name that ends in a year, as "2015", "2015(1)" or "March 31, 2015".
fn year(text: &str) -> bool {
    let text = text.split('(').next().unwrap_or_default();
    let last = text.split_whitespace().next_back().unwrap_or_default();
    last.len() == 4 && last.parse::<u16>().is_ok_and(|n| (1900..2100).contains(&n))
}

fn period(word: &str) -> bool {
    let word = word
        .trim_matches(|c: char| !c.is_alphabetic())
        .to_lowercase();
    const TIMES: [&str; 28] = [
        "year",
        "years",
        "quarter",
        "quarters",
        "month",
        "months",
        "week",
        "weeks",
        "ended",
        "ending",
        "fiscal",
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "annual",
        "calendar",
        "days",
        "period",
        "periods",
    ];
    TIMES.contains(&word.as_str())
}
