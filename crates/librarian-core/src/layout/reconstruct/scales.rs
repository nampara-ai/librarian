//! A plot lattice can have more occupied cells than a real schedule. Require
//! both exterior scales to be registered to the crossings, never cell centres.
use super::{Origin, PageInput};
use crate::layout::lattice::Grid;

fn calibrated(ticks: &mut [(f32, f64)], intervals: u32) -> bool {
    if ticks.len() < 5 || 3 * ticks.len() < 2 * intervals as usize {
        return false;
    }
    ticks.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let (start, low) = ticks[0];
    let (end, high) = ticks[ticks.len() - 1];
    if high <= low || end - start < 0.6 * intervals as f32 {
        return false;
    }
    let unit = (high - low) / f64::from(end - start);
    unit.is_finite()
        && ticks.windows(2).all(|pair| {
            let (i, v) = pair[1];
            i > pair[0].0 && ((v - low) - f64::from(i - start) * unit).abs() < 0.01 * unit
        })
}

pub(super) fn plot(page: &PageInput, grid: &Grid, available: &[bool]) -> bool {
    if grid.rows_only || grid.rows < 4 || grid.cols < 4 {
        return false;
    }
    let r = grid.bbox;
    let dx = r.w / grid.cols as f32;
    let dy = r.h / grid.rows as f32;
    if dx < 6.
        || dy < 6.
        || grid.cells.iter().any(|cell| {
            (cell.rect.x - r.x - cell.col as f32 * dx).abs() > 0.12 * dx
                || (cell.rect.y - r.y - cell.row as f32 * dy).abs() > 0.12 * dy
        })
    {
        return false;
    }
    // A frequency table may have exterior bin labels on both axes.
    // Require scattered words crossing multiple rulings in each direction.
    let mut vertical = std::collections::HashSet::new();
    let mut horizontal = std::collections::HashSet::new();
    let (mut labels, mut broken) = (0usize, 0usize);
    let mut x = Vec::new();
    let mut y = Vec::new();
    for (w, usable) in page.words.iter().zip(available) {
        if !usable || w.origin != Origin::Native || w.rotated {
            continue;
        }
        let b = w.bbox;
        if r.contains_center(&b) && w.text.chars().any(char::is_alphabetic) {
            labels += 1;
            let i = ((b.cx() - r.x) / dx).round();
            let j = ((b.cy() - r.y) / dy).round();
            let crosses_x =
                i > 0. && i < grid.cols as f32 && (b.cx() - r.x - i * dx).abs() <= 0.3 * b.w;
            let crosses_y =
                j > 0. && j < grid.rows as f32 && (b.cy() - r.y - j * dy).abs() <= 0.3 * b.h;
            if crosses_x {
                vertical.insert(i as u32);
            }
            if crosses_y {
                horizontal.insert(j as u32);
            }
            broken += usize::from(crosses_x || crosses_y);
        }
        let (axis, offset, count) = if b.cy() >= r.bottom() && b.cy() <= r.bottom() + 2.5 * b.h {
            (&mut x, (b.cx() - r.x) / dx, grid.cols)
        } else if b.right() <= r.x && b.right() >= r.x - 2.5 * b.h {
            (&mut y, (r.bottom() - b.cy()) / dy, grid.rows)
        } else {
            continue;
        };
        let index = offset.round();
        if (offset - index).abs() <= 0.22
            && index >= 0.
            && index <= count as f32
            && let Ok(value) = w.text.trim_end_matches('%').parse::<f64>()
            && value.is_finite()
        {
            axis.push((index, value));
        }
    }
    labels >= 12
        && broken * 5 >= labels
        && vertical.len() >= 3
        && horizontal.len() >= 3
        && calibrated(&mut x, grid.cols)
        && calibrated(&mut y, grid.rows)
}
