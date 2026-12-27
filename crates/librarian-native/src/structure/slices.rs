use librarian_core::layout::{PageInput, Rect, ShapeCell, TableShape, Word};

pub const ROWS: usize = 32;
const TALL: usize = 40;
const SLICE: usize = 28;
const HEADING: usize = 4;

struct Line<'a> {
    top: f32,
    bottom: f32,
    words: Vec<&'a Word>,
}

fn lines(page: &PageInput, area: Rect) -> Vec<Line<'_>> {
    let layer = page.has_hidden_ocr_layer();
    let mut words: Vec<&Word> = page
        .words
        .iter()
        .filter(|w| !w.rotated && w.bbox.finite() && page.readable(w, layer))
        .filter(|w| area.contains_center(&w.bbox))
        .collect();
    words.sort_by(|a, b| a.bbox.cy().total_cmp(&b.bbox.cy()));
    let mut found: Vec<Line> = Vec::new();
    let mut middle = f32::NEG_INFINITY;
    for word in words {
        let b = word.bbox;
        match found.last_mut() {
            Some(line) if b.cy() - middle <= 0.4 * b.h.max(line.bottom - line.top) => {
                line.top = line.top.min(b.y);
                line.bottom = line.bottom.max(b.bottom());
                line.words.push(word);
            }
            _ => {
                found.push(Line {
                    top: b.y,
                    bottom: b.bottom(),
                    words: vec![word],
                });
                middle = b.cy();
            }
        }
    }
    found
}

struct Heading {
    text: String,
    inset: f32,
}

fn headings(lines: &[Line], from: f32, to: f32) -> Vec<Option<Heading>> {
    let within = |w: &Word| w.bbox.cx() >= from && w.bbox.cx() < to;
    let words = lines.iter().flat_map(|l| &l.words);
    let left = words
        .filter(|w| within(w))
        .map(|w| w.bbox.x)
        .fold(f32::INFINITY, f32::min);
    lines
        .iter()
        .take(HEADING)
        .map(|line| {
            let mut words: Vec<&Word> = line.words.iter().copied().filter(|w| within(w)).collect();
            words.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
            let letters = texts.iter().flat_map(|t| t.chars());
            let telling = texts.len() >= 2 && letters.filter(|c| c.is_alphabetic()).count() >= 8;
            telling.then(|| Heading {
                text: texts.join(" "),
                inset: words[0].bbox.x - left,
            })
        })
        .collect()
}

fn level(page: &PageInput, area: Rect) -> Vec<Rect> {
    let drawn = page.rules.iter().chain(&page.fills);
    let mut found: Vec<Rect> = drawn
        .filter(|r| {
            r.w > 2.0 * r.h
                && r.y <= area.bottom() + 2.0
                && r.bottom() >= area.y - 2.0
                && r.x < area.right()
                && r.right() > area.x
        })
        .copied()
        .collect();
    found.sort_by(|a, b| {
        (a.y.round(), a.x)
            .partial_cmp(&(b.y.round(), b.x))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut joined: Vec<Rect> = Vec::new();
    for rule in found {
        match joined.last_mut() {
            Some(last) if last.y.round() == rule.y.round() && rule.x - last.right() <= 2.0 => {
                *last = last.union(&rule);
            }
            _ => joined.push(rule),
        }
    }
    joined
}

fn halved(rules: &[Rect], area: Rect, middle: f32) -> bool {
    let whole = |from: f32, to: f32| {
        rules
            .iter()
            .any(|r| r.x >= from - 4.0 && r.right() <= to + 4.0 && r.w >= 0.85 * (to - from))
    };
    whole(area.x, middle) && whole(middle, area.right())
}

fn titled(page: &PageInput, area: Rect, size: f32, middle: f32) -> bool {
    let above = Rect::from_edges(area.x, area.y - 3.0 * size, area.right(), area.bottom());
    let said = |line: &Line, left: bool| {
        let words = line.words.iter().filter(|w| (w.bbox.cx() < middle) == left);
        let mut words: Vec<&&Word> = words.collect();
        words.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        texts.join(" ")
    };
    let wordy = |text: &str| text.chars().filter(|c| c.is_alphabetic()).count() >= 4;
    lines(page, above)
        .iter()
        .take(HEADING)
        .map(|line| (said(line, true), said(line, false)))
        .take_while(|(left, right)| left != right || left.is_empty())
        .any(|(left, right)| wordy(&left) && wordy(&right))
}

pub fn abreast(page: &PageInput, area: Rect) -> Vec<Rect> {
    let lines = lines(page, area);
    let mut boxes: Vec<Rect> = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| w.bbox))
        .collect();
    let mut heights: Vec<f32> = boxes.iter().map(|b| b.h).collect();
    if lines.len() < 4 || heights.is_empty() {
        return vec![area];
    }
    heights.sort_by(f32::total_cmp);
    let size = heights[heights.len() / 2];
    boxes.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut reach = boxes[0].right();
    let mut gaps = Vec::new();
    for b in &boxes[1..] {
        if b.x - reach >= 0.5 * size {
            gaps.push((reach, b.x));
        }
        reach = reach.max(b.right());
    }
    let rules = level(page, area);
    let mut gaps: Vec<f32> = gaps
        .into_iter()
        .filter(|(from, to)| {
            let middle = 0.5 * (from + to);
            to - from >= size
                && !rules.iter().any(|r| r.x < *from && r.right() > *to)
                && (titled(page, area, size, middle) || halved(&rules, area, middle))
        })
        .map(|(from, to)| 0.5 * (from + to))
        .collect();
    gaps.push(area.right());
    let same = |a: &[Option<Heading>], b: &[Option<Heading>]| {
        a.iter().zip(b).any(|pair| match pair {
            (Some(a), Some(b)) => a.text == b.text && (a.inset - b.inset).abs() <= 2.0 * size,
            _ => false,
        })
    };
    for (index, first) in gaps[..gaps.len() - 1].iter().enumerate() {
        let title = headings(&lines, area.x, *first);
        let mut edges = vec![area.x, *first];
        for gap in &gaps[index + 1..] {
            if same(&title, &headings(&lines, edges[edges.len() - 1], *gap)) {
                edges.push(*gap);
            }
        }
        let whole = edges.len() > 2 && edges[edges.len() - 1] == area.right();
        if whole {
            return edges
                .windows(2)
                .map(|pair| Rect::from_edges(pair[0], area.y, pair[1], area.bottom()))
                .collect();
        }
    }
    vec![area]
}

pub fn cut(page: &PageInput, area: Rect) -> Vec<Rect> {
    let lines = lines(page, area);
    if lines.len() <= TALL {
        return vec![area];
    }
    let mut edges = vec![area.y];
    let mut start = 0;
    while lines.len() - start > SLICE {
        let left = lines.len() - start;
        let most = if left < 2 * SLICE {
            left.div_ceil(2)
        } else {
            SLICE
        };
        let gap = |at: &usize| lines[*at].top - lines[*at - 1].bottom;
        let window = start + most * 3 / 4..=start + most;
        let Some(at) = window.max_by(|a, b| gap(a).total_cmp(&gap(b))) else {
            break;
        };
        edges.push(0.5 * (lines[at].top + lines[at - 1].bottom));
        start = at;
    }
    edges.push(area.bottom());
    edges
        .windows(2)
        .map(|pair| Rect::from_edges(area.x, pair[0], area.right(), pair[1]))
        .collect()
}

fn centres<'a>(shapes: impl Iterator<Item = &'a TableShape>, cols: u32) -> Vec<Option<f32>> {
    let mut sums = vec![(0.0f32, 0u32); cols as usize];
    for cell in shapes.flat_map(|s| &s.cells).filter(|c| c.colspan == 1) {
        if let Some(sum) = sums.get_mut(cell.col as usize) {
            sum.0 += cell.bbox.cx();
            sum.1 += 1;
        }
    }
    let mean = |(sum, count): &(f32, u32)| (*count > 0).then(|| sum / *count as f32);
    sums.iter().map(mean).collect()
}

fn fit(own: &[Option<f32>], whole: &[Option<f32>]) -> Vec<u32> {
    let (rows, cols) = (own.len(), whole.len());
    let away = |a: Option<f32>, b: Option<f32>| match (a, b) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => 0.0,
    };
    let mut best = vec![vec![f32::INFINITY; cols + 1]; rows + 1];
    best[0].fill(0.0);
    for r in 1..=rows {
        for c in r..=cols {
            let here = best[r - 1][c - 1] + away(own[r - 1], whole[c - 1]);
            best[r][c] = here.min(best[r][c - 1]);
        }
    }
    let mut found = vec![0; rows];
    let (mut r, mut c) = (rows, cols);
    while r > 0 && c > 0 {
        if c > r && best[r][c - 1] <= best[r][c] {
            c -= 1;
            continue;
        }
        found[r - 1] = (c - 1) as u32;
        (r, c) = (r - 1, c - 1);
    }
    found
}

fn realigned(shape: TableShape, whole: &[Option<f32>]) -> TableShape {
    let own = centres(std::iter::once(&shape), shape.cols);
    let slots = fit(&own, whole);
    let cols = whole.len() as u32;
    let mut taken = vec![false; (shape.rows * cols) as usize];
    let mut cells = Vec::with_capacity(taken.len());
    for mut cell in shape.cells {
        let last = slots[(cell.col + cell.colspan - 1) as usize];
        cell.col = slots[cell.col as usize];
        cell.colspan = last - cell.col + 1;
        for r in cell.row..cell.row + cell.rowspan {
            for c in cell.col..=last {
                taken[(r * cols + c) as usize] = true;
            }
        }
        cells.push(cell);
    }
    for slot in (0..taken.len()).filter(|s| !taken[*s]) {
        let (row, col) = (slot as u32 / cols, slot as u32 % cols);
        let level = cells.iter().find(|c| c.row == row);
        let level = level.map_or(Rect::default(), |c| c.bbox);
        cells.push(ShapeCell {
            row,
            col,
            rowspan: 1,
            colspan: 1,
            header: false,
            empty: true,
            words: Vec::new(),
            bbox: Rect::new(
                whole[col as usize].unwrap_or(level.x),
                level.y,
                0.0,
                level.h,
            ),
        });
    }
    TableShape {
        rows: shape.rows,
        cols,
        cells,
    }
}

pub fn stitch(shapes: Vec<TableShape>) -> Option<TableShape> {
    let cols = shapes.iter().map(|s| s.cols).max()?;
    let columns = centres(shapes.iter().filter(|s| s.cols == cols), cols);
    let mut whole = TableShape {
        rows: 0,
        cols,
        cells: Vec::new(),
    };
    for (index, shape) in shapes.into_iter().enumerate() {
        let shape = if shape.cols == cols {
            shape
        } else {
            realigned(shape, &columns)
        };
        for mut cell in shape.cells {
            cell.row += whole.rows;
            cell.header &= index == 0;
            whole.cells.push(cell);
        }
        whole.rows += shape.rows;
    }
    Some(whole)
}

#[cfg(test)]
mod tests {
    use super::stitch;
    use librarian_core::layout::{Rect, ShapeCell, TableShape};

    fn shape(centres: &[f32], rows: u32) -> TableShape {
        let cells = (0..rows)
            .flat_map(|row| {
                centres.iter().enumerate().map(move |(col, x)| ShapeCell {
                    row,
                    col: col as u32,
                    rowspan: 1,
                    colspan: 1,
                    header: row == 0,
                    empty: false,
                    words: Vec::new(),
                    bbox: Rect::new(x - 5.0, 20.0 * row as f32, 10.0, 10.0),
                })
            })
            .collect();
        TableShape {
            rows,
            cols: centres.len() as u32,
            cells,
        }
    }

    #[test]
    fn a_slice_with_a_blank_column_keeps_its_values_under_their_headings() {
        let whole = stitch(vec![
            shape(&[10.0, 50.0, 90.0, 130.0], 3),
            shape(&[52.0, 88.0, 131.0], 2),
        ])
        .unwrap();
        assert_eq!((whole.rows, whole.cols), (5, 4));
        assert_eq!(whole.cells.len(), 20);
        assert_eq!(whole.cells.iter().filter(|c| c.header).count(), 4);
        for row in 3..5 {
            let filled = whole.cells.iter().filter(|c| c.row == row && !c.empty);
            assert_eq!(filled.map(|c| c.col).collect::<Vec<_>>(), [1, 2, 3]);
        }
    }
}
