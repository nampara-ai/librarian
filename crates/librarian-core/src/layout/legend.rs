//! A chart can print its series labels just once. A projected slot refers
//! to one printed heading, never to another projection or to a body value.
use super::{Element, Role};

const INVALID: &str = "Invalid shared chart key";

impl Element {
    /// At a document boundary, confirm that every repeated chart key is
    /// backed by one picture on the same page. Preserve ordinary tables.
    pub fn check_legend_sources<'a>(
        elements: impl Iterator<Item = &'a Self> + Clone,
    ) -> Result<(), &'static str> {
        let mut pending = std::collections::BTreeSet::new();
        for e in elements.clone() {
            if e.legend_owners()?.is_some() {
                let id = e.source_figure.as_deref().ok_or(INVALID)?;
                if !pending.insert((e.page, id)) {
                    return Err(INVALID);
                }
            }
        }
        if pending.is_empty() {
            return Ok(());
        }
        for e in elements {
            if e.role == Role::Picture {
                pending.remove(&(e.page, e.id.as_str()));
            }
        }
        if pending.is_empty() {
            Ok(())
        } else {
            Err(INVALID)
        }
    }

    /// Resolve every display slot to a physical cell index. Indices address
    /// the original cell array, even when it is out of order. None means
    /// that every cell is independent. Check before removing word evidence.
    pub fn legend_owners(&self) -> Result<Option<Vec<usize>>, &'static str> {
        if !self.cells.iter().any(|c| c.legend_col.is_some()) {
            return Ok(None);
        }
        // Only paired series grouped under an explicit, two-level heading
        // are supported. Keep both the address map and projection bounded.
        if self.role != Role::Table
            || self
                .source_figure
                .as_ref()
                .is_none_or(|s| s.trim().is_empty() || s == &self.id)
            || !(5..=17).contains(&self.cols)
            || self.cols.is_multiple_of(2)
            || !(3..=66).contains(&self.rows)
            || self.cells.len() > (self.rows * self.cols) as usize
        {
            return Err(INVALID);
        }
        let width = self.cols as usize;
        let mut grid = vec![None; width * self.rows as usize];
        let mut owners = (0..self.cells.len()).collect::<Vec<_>>();
        for (i, c) in self.cells.iter().enumerate() {
            let key = c.row == 1 && c.col > 2;
            let span = match (c.row, c.col) {
                (0, 0) => (2, 1),
                (0, col) if col % 2 == 1 => (1, 2),
                (0, _) | (1, 0) => return Err(INVALID),
                _ => (1, 1),
            };
            if c.row >= self.rows
                || c.col >= self.cols
                || (c.rowspan, c.colspan) != span
                || c.header != (c.row < 2)
                || key != c.legend_col.is_some()
                || grid[c.row as usize * width + c.col as usize]
                    .replace(i)
                    .is_some()
            {
                return Err(INVALID);
            }
        }
        // Require each anchor once. In the first row only the left edges of
        // grouped headings own an address. The corner spans both rows.
        for (k, slot) in grid.iter().enumerate() {
            if slot.is_none() && !(k == width || k < width && k > 0 && k % 2 == 0) {
                return Err(INVALID);
            }
        }
        for col in 1..width {
            let owner = 1 + (col - 1) % 2;
            let j = grid[width + owner].ok_or(INVALID)?;
            let printed = &self.cells[j];
            if !printed.bbox.finite() || printed.bbox.w <= 0. || printed.bbox.h <= 0. {
                return Err(INVALID);
            }
            // Match the per-edit byte limit, with at most eight panels.
            if printed.text.len() > 1_048_576 {
                return Err(INVALID);
            }
            if col == owner {
                continue;
            }
            let i = grid[width + col].ok_or(INVALID)?;
            let c = &self.cells[i];
            if c.legend_col != Some(owner as u32)
                || !c.text.is_empty()
                || c.bbox != printed.bbox
                || !c.words.is_empty()
                || !c.spans.is_empty()
            {
                return Err(INVALID);
            }
            owners[i] = j;
        }
        Ok(Some(owners))
    }
}
