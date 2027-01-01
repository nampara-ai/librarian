//! A group is a link back to an existing grid. Never infer cells from the
//! number of detector boxes, or make a second owner for a child block.
use super::{Anchor, Block, Document, PageInput, RegionKind, Role, TableGroup};
use crate::layout::Element;
use std::collections::BTreeMap;

fn complete(e: &Element) -> bool {
    if e.cells.len() < 4
        || e.words.is_empty()
        || e.rows < 2
        || e.cols < 2
        || e.source_figure.is_some()
    {
        return false;
    }
    let Some(size) = e.rows.checked_mul(e.cols) else {
        return false;
    };
    // Dense expansion is bounded by the observed cells, never by a declared
    // coordinate. Reject incomplete grids rather than filling missing cells.
    if size as usize > 4 * e.cells.len() {
        return false;
    }
    let mut seen = vec![false; size as usize];
    for c in &e.cells {
        if c.row >= e.rows
            || c.col >= e.cols
            || c.rowspan == 0
            || c.colspan == 0
            || c.rowspan > e.rows - c.row
            || c.colspan > e.cols - c.col
        {
            return false;
        }
        for row in c.row..c.row + c.rowspan {
            for col in c.col..c.col + c.colspan {
                if std::mem::replace(&mut seen[(row * e.cols + col) as usize], true) {
                    return false;
                }
            }
        }
    }
    seen.into_iter().all(|x| x)
}

pub(super) fn groups(doc: &Document, p: &PageInput, blocks: &[Block]) -> Vec<TableGroup> {
    let mut children = BTreeMap::<u32, Vec<u32>>::new();
    for (j, b) in blocks.iter().enumerate() {
        if let [index] = b.elements.as_slice()
            && !b.words.is_empty()
            && doc.elements[*index as usize].role == Role::Table
        {
            children.entry(*index).or_default().push(j as u32);
        }
    }
    let mut out = Vec::new();
    for (element, indices) in children {
        let e = &doc.elements[element as usize];
        let r = e.bbox;
        if indices.len() < 2
            || !r.finite()
            || r.x < 0.
            || r.y < 0.
            || r.w <= 0.
            || r.h <= 0.
            || r.right() > p.width
            || r.bottom() > p.height
            || !complete(e)
        {
            continue;
        }
        let mut matches = 0;
        let mut words = 0;
        for &i in &indices {
            let child = &blocks[i as usize];
            if matches!(child.kind, RegionKind::Formula | RegionKind::Picture) {
                break;
            }
            words += child.words.len();
            if matches!(child.anchor, Anchor::Region(_))
                && child.kind == RegionKind::Table
                && child.bbox.intersection_area(&r) > 0.82 * child.bbox.area().max(r.area())
            {
                matches += 1;
            }
        }
        // Slots were uniquely claimed and checked against the cell sequence.
        // A hidden, missing or mixed child necessarily leaves a short count.
        if words == e.words.len() && matches == 1 {
            out.push(TableGroup {
                element,
                children: indices,
            });
        }
    }
    out
}
