//! Line-numbered, fixed-pitch testimony. Keep printed row breaks within
//! each turn. A page of interrupted speech often contains many double
//! dashes, which on other pages may be a useful signal for source code.
use super::{Ctx, Font, Origin, PageInput, PageResult, Role, Word, element, union_all};
use crate::layout::{
    text::{self, Join, Line, word_baseline},
    typewriter,
};
use std::collections::{HashMap, HashSet};

struct Sheet<'a> {
    page: &'a PageInput,
    marks: Vec<u32>,
    rows: Vec<Vec<u32>>,
    left: f32,
    em: f32,
    pitch: f32,
}

fn native(w: &Word, face: u32, em: f32) -> bool {
    w.origin == Origin::Native
        && !w.rotated
        && !w.hidden
        && w.excluded.is_none()
        && w.bbox.finite()
        && !w.leftward
        && (!w.hyphen || matches!(w.text.as_str(), "-" | "--"))
        && !w.has_glyph_readings()
        && !w.text.is_empty()
        && w.marks.is_empty()
        && w.scripts.is_empty()
        && w.superscript_start.is_none()
        && w.ink_font.is_none()
        && w.font == face
        && (w.size - em).abs() <= 0.1 * em
}

impl<'a> Sheet<'a> {
    fn plain(page: &PageInput) -> bool {
        page.words.len() <= 4096
            && page.images.is_empty()
            && page.fills.is_empty()
            && page.drawings.is_empty()
            && page.outlined.is_empty()
            && page.frames.is_empty()
            && page.regions.as_ref().is_none_or(Vec::is_empty)
            && page
                .overlays
                .as_ref()
                .is_none_or(|r| r.complete && r.items.is_empty())
    }

    fn read(page: &'a PageInput, fonts: &[Font]) -> Option<Self> {
        if !Self::plain(page) || !page.rules.is_empty() || !page.links.is_empty() {
            return None;
        }
        // PDF producers can print a complete column first, or emit the
        // number at the start of each row. Find the same narrow, isolated
        // column in either order. Any unrelated word in it vetoes the fit.
        let first = page
            .words
            .iter()
            .find(|w| w.text == "1" && w.bbox.right() <= 0.25 * page.width)?;
        let em = first.size;
        let right = first.bbox.right();
        if !(4.0..=36.0).contains(&em) {
            return None;
        }
        let marks = page
            .words
            .iter()
            .enumerate()
            .filter_map(|(i, w)| (w.bbox.x < right + 0.5 * em).then_some(i as u32))
            .collect::<Vec<_>>();
        if !(15..=128).contains(&marks.len()) {
            return None;
        }
        let top = word_baseline(first);
        let pitch = word_baseline(&page.words[marks[1] as usize]) - top;
        if !(1.15..=3.5).contains(&(pitch / em)) {
            return None;
        }
        for (i, &id) in marks.iter().enumerate() {
            let w = &page.words[id as usize];
            if !native(w, first.font, em)
                || w.text.len() > 3
                || w.text.parse::<usize>().ok() != Some(i + 1)
                || (w.bbox.right() - right).abs() > 0.15 * em
                || (word_baseline(w) - top - i as f32 * pitch).abs() > 0.18 * em
            {
                return None;
            }
        }
        let sheet = Self {
            page,
            rows: vec![Vec::new(); marks.len()],
            marks,
            left: page.width,
            em,
            pitch,
        }
        .fill(top, Some(right), first.font)?;
        if !fonts.get(first.font as usize)?.mono && !sheet.fixed_cells() {
            return None;
        }
        Some(sheet)
    }

    // A subset font can lose its fixed pitch flag. Require row-by-row
    // PDF line identity plus compatible printed advances across many words.
    fn fixed_cells(&self) -> bool {
        let mut observed = 0;
        // A row can be drawn in separate pieces. No source line may
        // contribute to more than one physical row.
        let mut owners = HashMap::new();
        for (row, &mark) in self.rows.iter().zip(&self.marks) {
            for &id in std::iter::once(&mark).chain(row) {
                let w = self.word(id);
                if owners.insert(w.line, mark).is_some_and(|prev| prev != mark) {
                    return false;
                }
                let n = w.text.chars().count();
                if n >= 4 {
                    let width = w.bbox.w / w.size;
                    let cells = 0.6 * n as f32;
                    // Left and right side bearings can account for one cell.
                    if width < cells - 0.65 || width > cells + 0.1 {
                        return false;
                    }
                    observed += 1;
                }
            }
        }
        observed >= self.rows.len()
    }

    fn fill(mut self, top: f32, margin: Option<f32>, face: u32) -> Option<Self> {
        for (i, w) in self.page.words.iter().enumerate() {
            if self.marks.binary_search(&(i as u32)).is_ok() {
                continue;
            }
            let pos = (word_baseline(w) - top) / self.pitch;
            if pos <= -0.49 || pos >= self.rows.len() as f32 - 0.51 {
                continue;
            }
            if margin.is_some_and(|x| w.bbox.x < x + 1.5 * self.em)
                || (pos - pos.round()).abs() > 0.15
                || !native(w, face, self.em)
            {
                return None;
            }
            self.left = self.left.min(w.bbox.x);
            self.rows.get_mut(pos.round() as usize)?.push(i as u32);
        }
        for row in &mut self.rows {
            let x = |&id: &u32| self.page.words[id as usize].bbox.x;
            row.sort_by(|a, b| x(a).total_cmp(&x(b)));
        }
        Some(self)
    }

    fn divider(&self, row: &[u32]) -> bool {
        let dashes = match row.split_last() {
            Some((&id, rest)) if self.word(id).text.eq_ignore_ascii_case("x") => rest,
            _ => row,
        };
        dashes.len() >= 8 && dashes.iter().all(|&j| self.word(j).text == "-")
    }

    // A cover can repeat the numbered caption. The next sheet supplies
    // evidence for the line boundaries only. All text and slot IDs must
    // come from this page, in the same physical rows.
    fn cover(page: &'a PageInput, fonts: &[Font], nearby: &[&PageInput]) -> Option<Self> {
        if !Self::plain(page) {
            return None;
        }
        let next = page.number.checked_add(1)?;
        let template = Sheet::read(nearby.iter().find(|p| p.number == next)?, fonts)?;
        template.captions()?;
        let start = template.rows.iter().position(|r| template.divider(r))?;
        let end = template.rows.iter().rposition(|r| template.divider(r))?;
        let model = &template.rows[start..=end];
        let em = template.em;
        let pitch = template.pitch;
        let mark = page
            .words
            .iter()
            .filter(|w| w.text == "-")
            .min_by(|a, b| word_baseline(a).total_cmp(&word_baseline(b)))?;
        if !fonts.get(mark.font as usize)?.mono {
            return None;
        }
        let top = word_baseline(mark);
        let bottom = top + (model.len() - 1) as f32 * pitch;
        if page
            .rules
            .iter()
            .chain(page.links.iter().map(|l| &l.rect))
            .any(|r| r.y <= bottom + 0.25 * em && r.bottom() >= top - em)
        {
            return None;
        }
        let copy = Self {
            page,
            marks: Vec::new(),
            rows: vec![Vec::new(); model.len()],
            left: page.width,
            em,
            pitch,
        }
        .fill(top, None, mark.font)?;
        for (row, printed) in copy.rows.iter().zip(model) {
            if !row
                .iter()
                .map(|&id| &copy.word(id).text)
                .eq(printed.iter().map(|&id| &template.word(id).text))
            {
                return None;
            }
        }
        Some(copy)
    }

    fn word(&self, id: u32) -> &Word {
        &self.page.words[id as usize]
    }

    fn label_len(&self, row: &[u32]) -> Option<usize> {
        let mut letters = 0;
        for (i, &id) in row.iter().take(7).enumerate() {
            let word = &self.word(id).text;
            if word.contains(char::is_lowercase) || word.contains(char::is_numeric) {
                return None;
            }
            letters += word.chars().filter(|c| c.is_uppercase()).count();
            if word.ends_with(':') {
                return (letters >= 3).then_some(i + 1);
            }
        }
        None
    }

    fn speaker(&self, row: &[u32]) -> bool {
        self.label_len(row).is_some()
    }

    // A rapid exchange can imitate two text columns. Require two complete
    // inset labels in this specific region, not merely elsewhere on the page.
    fn exchange(&self, ids: &[u32]) -> bool {
        let owned: HashSet<_> = ids.iter().copied().collect();
        self.rows
            .iter()
            .filter(|row| {
                row.first()
                    .is_some_and(|&id| self.word(id).bbox.x >= self.left + 2. * self.em)
                    && self
                        .label_len(row)
                        .is_some_and(|n| row[..n].iter().all(|id| owned.contains(id)))
            })
            .take(2)
            .count()
            == 2
    }

    // Distinguish the centered subject of a new exchange from a
    // speaker's name. The latter always has a name-ending colon.
    fn section(&self, row: &[u32]) -> bool {
        if row.len() < 2 || self.word(row[0]).bbox.x < self.left + self.em {
            return false;
        }
        let mut letters = 0;
        for &id in row {
            let word = &self.word(id).text;
            if word.contains(|c: char| c == ':' || c.is_lowercase() || c.is_numeric()) {
                return false;
            }
            letters += word.chars().filter(|c| c.is_uppercase()).count();
        }
        letters >= 8
    }

    // Some reporters use the same tab after a speaker name and after
    // a sentence. Require the tab to be witnessed by two labels here.
    fn sentence_tab(&self, x: f32) -> Option<f32> {
        let mut first: Option<f32> = None;
        for row in &self.rows {
            let Some(n) = self.label_len(row) else {
                continue;
            };
            if n == row.len() || (self.word(row[0]).bbox.x - x).abs() > 0.4 * self.em {
                continue;
            }
            let gap = self.word(row[n]).bbox.x - self.word(row[n - 1]).bbox.right();
            if gap > 2. * self.em && gap <= 6. * self.em {
                if let Some(f) = first {
                    return ((gap - f).abs() <= 0.4 * self.em).then_some(gap);
                }
                first = Some(gap);
            }
        }
        None
    }

    fn code_word(word: &str) -> bool {
        if word == "--" || !typewriter::program_text(word) {
            return false;
        }
        // A numeric section reference with parenthesized subdivisions
        // can have the same punctuation as a function call.
        let t = word.trim_end_matches([',', '.', ';', ':']);
        let Some((section, tail)) = t.split_once('(') else {
            return true;
        };
        let subsection = section.len() == 1
            && section.as_bytes()[0].is_ascii_alphabetic()
            && tail.starts_with(|c: char| c.is_ascii_digit())
            && tail.contains(")(");
        section.is_empty()
            || !(subsection || section.bytes().all(|b| b.is_ascii_digit()))
            || !tail.strip_suffix(')').is_some_and(|parts| {
                parts.split(")(").all(|p| {
                    (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())
                })
            })
    }

    fn indent(&self) -> Option<f32> {
        let mut inset = None;
        for row in &self.rows {
            if let Some(&id) = row.first() {
                let x = self.word(id).bbox.x;
                if x >= self.left + 2. * self.em
                    && self.speaker(row)
                    && (x - *inset.get_or_insert(x)).abs() > 0.4 * self.em
                {
                    return None;
                }
            }
        }
        inset
    }

    fn same_grid(&self, other: &Sheet<'_>) -> bool {
        other.rows.len() == self.rows.len()
            && (other.em - self.em).abs() <= 0.1 * self.em
            && (other.pitch - self.pitch).abs() <= 0.1 * self.em
            && (other.left - self.left).abs() <= 0.5 * self.em
            && other.word(other.marks[0]).font == self.word(self.marks[0]).font
    }

    // A short introductory sheet between the caption and the first
    // speakers may be set with hanging indents. Keep a flush-left entry
    // with its indented continuation rows, including a printed locator.
    fn entries(&self, fonts: &[Font], nearby: &[&PageInput]) -> Option<Vec<Vec<usize>>> {
        let title = self.rows.first()?;
        if title.is_empty()
            || title
                .iter()
                .any(|&i| self.word(i).text.contains(char::is_lowercase))
            || !title
                .iter()
                .any(|&i| self.word(i).text.contains(char::is_uppercase))
        {
            return None;
        }
        let end = self.rows.iter().position(Vec::is_empty)?;
        if end < 5 || self.rows[end..].iter().any(|r| !r.is_empty()) {
            return None;
        }
        let mut groups = vec![vec![0]];
        let mut inset = None;
        let mut hanging = true;
        for (i, row) in self.rows[1..end].iter().enumerate() {
            let x = self.word(*row.first()?).bbox.x;
            if (x - self.left).abs() <= 0.4 * self.em {
                if hanging {
                    groups.push(Vec::new());
                }
                hanging = false;
            } else {
                if i == 0
                    || x < self.left + self.em
                    || (x - *inset.get_or_insert(x)).abs() > 0.4 * self.em
                {
                    return None;
                }
                hanging = true;
            }
            groups.last_mut()?.push(i + 1);
        }
        if groups.len() < 3 || !hanging {
            return None;
        }
        let prior = nearby.iter().any(|page| {
            page.number < self.page.number
                && self.page.number - page.number <= 2
                && Sheet::read(page, fonts)
                    .is_some_and(|s| self.same_grid(&s) && s.captions().is_some())
        });
        prior.then_some(groups)
    }

    // A long entry can overrun the inferred first column. Only absorb
    // an orphan when all cells already follow the physical rows, and
    // exactly one label plus that whole orphan completes the grid.
    fn restore_entry(
        &self,
        ctx: &Ctx,
        result: &mut PageResult,
        fonts: &[Font],
        nearby: &[&PageInput],
    ) -> Option<()> {
        let i = result.elements.iter().position(|e| e.role == Role::Table)?;
        let table = &result.elements[i];
        let tail = result.elements.get(i + 1)?;
        if table.cols != 2
            || table.evidence != super::Evidence::Layout
            || table.cells.len() != 2 * table.rows as usize
            || table.rows as usize + 1 != self.rows.iter().take_while(|r| !r.is_empty()).count()
            || tail.role != Role::Paragraph
            || tail.words.is_empty()
            || tail.image_asset.is_some()
            || tail.source_figure.is_some()
        {
            return None;
        }
        self.entries(fonts, nearby)?;
        let mut edge = ctx.page.width;
        let mut locators = 0;
        let mut target = None;
        for (j, pair) in table.cells.chunks_exact(2).enumerate() {
            let left = &pair[0];
            let right = &pair[1];
            if pair.iter().enumerate().any(|(c, cell)| {
                cell.row as usize != j
                    || cell.col as usize != c
                    || cell.rowspan != 1
                    || cell.colspan != 1
                    || cell.legend_col.is_some()
            }) {
                return None;
            }
            if let Some(&id) = right.words.first() {
                if j > 0 {
                    if right.words.len() != 1
                        || !self.word(id).text.bytes().all(|b| b.is_ascii_digit())
                    {
                        return None;
                    }
                    locators += 1;
                }
                edge = edge.min(self.word(id).bbox.x);
            }
            let label = self.rows[j + 1].strip_suffix(right.words.as_slice())?;
            let missing = label.strip_prefix(left.words.as_slice())?;
            if !missing.is_empty() {
                if missing != tail.words || target.is_some() || left.words.is_empty() {
                    return None;
                }
                target = Some((2 * j, label));
            }
        }
        let (k, label) = target?;
        if locators < 2
            || self.word(*label.last()?).bbox.right() + self.em >= edge
            || label
                .windows(2)
                .any(|p| self.word(p[1]).bbox.x - self.word(p[0]).bbox.right() > 2. * self.em)
        {
            return None;
        }
        let composed = super::cell_text(ctx, label);
        if composed.text != super::plain(ctx, label) {
            return None;
        }
        let table = &mut result.elements[i];
        let cell = &mut table.cells[k];
        cell.text = composed.text;
        cell.spans = composed.spans;
        cell.words = label.to_vec();
        cell.bbox = union_all(label.iter().map(|&id| self.word(id).bbox));
        table.bbox = union_all([table.bbox, cell.bbox]);
        table.words = table
            .cells
            .iter()
            .flat_map(|c| c.words.iter().copied())
            .collect();
        table.text = crate::layout::overprint::table_text(&table.cells);
        result.elements.remove(i + 1);
        result.flows.remove(i + 1);
        Some(())
    }

    fn turns(&self, fonts: &[Font], nearby: &[&PageInput]) -> Option<Vec<Vec<usize>>> {
        // Nearby evidence must include two independently printed attributions.
        // Repeated line breaks or a monospaced font alone also occur in code.
        let mut inset = self.indent();
        let mut count = usize::from(inset.is_some());
        // Long answers can run for several pages. Only look through a
        // continuous run of sheets with the same grid, in each direction.
        for step in [-1, 1] {
            let mut number = self.page.number;
            while let Some(next) = number.checked_add_signed(step) {
                let Some(p) = nearby.iter().find(|p| p.number == next) else {
                    break;
                };
                let Some(sheet) = Sheet::read(p, fonts) else {
                    break;
                };
                if !self.same_grid(&sheet) {
                    break;
                }
                if let Some(x) = sheet.indent() {
                    if (x - *inset.get_or_insert(x)).abs() > 0.4 * self.em {
                        return None;
                    }
                    count += 1;
                }
                number = next;
                if count >= 2 && next.abs_diff(self.page.number) >= 3 {
                    break;
                }
            }
        }
        let x = inset?;
        if count < 2 {
            return None;
        }
        if let Some(entries) = self.entries(fonts, nearby) {
            return Some(entries);
        }
        let mut starts = 0;
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut boundary = true;
        let mut centered = false;
        let mut section = false;
        let tab = self.sentence_tab(x);
        for (i, row) in self.rows.iter().enumerate() {
            let Some(&first) = row.first() else {
                boundary = true;
                continue;
            };
            let at = self.word(first).bbox.x;
            let start = (at - x).abs() <= 0.4 * self.em;
            for (i, pair) in row.windows(2).enumerate() {
                let before = self.word(pair[0]);
                let gap = self.word(pair[1]).bbox.x - before.bbox.right();
                if gap > 2. * self.em {
                    let label = before.text.ends_with(':') && self.label_len(row) == Some(i + 1);
                    let sentence = i >= 2
                        && before.text.ends_with(['.', '?', '!'])
                        && self.word(pair[1]).text.starts_with(char::is_uppercase)
                        && tab.is_some_and(|t| (gap - t).abs() <= 0.4 * self.em);
                    if !start || gap > 6. * self.em || !(label || sentence) {
                        return None;
                    }
                }
            }
            if row.iter().any(|&j| Self::code_word(&self.word(j).text)) {
                return None;
            }
            let middle = !start && (at - self.left).abs() > 0.4 * self.em;
            starts += usize::from(start);
            let display = self.section(row);
            if boundary || display != section || (!display && (start || middle != centered)) {
                groups.push(Vec::new());
            }
            boundary = false;
            centered = middle;
            section = display;
            groups.last_mut()?.push(i);
        }
        (starts >= 2).then_some(groups)
    }

    // A valid bracket column says nothing about a separate grid of
    // witnesses or exhibits below it. A table crossing a divider can
    // only be the margin artefact when its first column *is* the line
    // numbers, row for row, and the outside rows have no internal tabs.
    fn caption_table(&self, e: &super::Element) -> bool {
        let Some(start) = self.rows.iter().position(|r| self.divider(r)) else {
            return false;
        };
        let end = self
            .rows
            .iter()
            .rposition(|r| self.divider(r))
            .unwrap_or(start);
        let caption: HashSet<_> = self.rows[start..=end].iter().flatten().copied().collect();
        if !e.words.iter().any(|id| caption.contains(id)) {
            return false;
        }
        if e.words.iter().all(|id| caption.contains(id)) {
            return true;
        }
        let Some(first) = e.cells.iter().find(|c| c.row == 0 && c.col == 0) else {
            return false;
        };
        let Some(offset) = self
            .marks
            .iter()
            .position(|id| first.words.as_slice() == [*id])
        else {
            return false;
        };
        let count = e.rows as usize;
        if offset + count > self.rows.len()
            || e.cells.iter().filter(|c| c.col == 0).count() != count
        {
            return false;
        }
        for c in &e.cells {
            let i = offset + c.row as usize;
            if i >= offset + count || c.rowspan != 1 || c.legend_col.is_some() {
                return false;
            }
            if c.col == 0 {
                if c.colspan != 1 || c.words != [self.marks[i]] {
                    return false;
                }
            } else if !(start..=end).contains(&i)
                && !c.words.iter().all(|w| self.rows[i].contains(w))
            {
                return false;
            }
        }
        (offset..offset + count).all(|i| {
            (start..=end).contains(&i)
                || self.rows[i].windows(2).all(|pair| {
                    self.word(pair[1]).bbox.x - self.word(pair[0]).bbox.right() <= 1.5 * self.em
                })
        })
    }

    // Some numbered cover sheets print several case captions one below
    // another. Verify each divider, bracket column and side reference.
    fn captions(&self) -> Option<Vec<Vec<usize>>> {
        let dividers = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| self.divider(row).then_some(i))
            .collect::<Vec<_>>();
        if dividers.len() < 2 {
            return None;
        }
        let mut edge = None;
        let mut symbol = None;
        for pair in dividers.windows(2) {
            if pair[1] - pair[0] < 4 {
                return None;
            }
            let mut labels = 0;
            for row in &self.rows[pair[0] + 1..pair[1]] {
                let mark = row
                    .iter()
                    .position(|&j| matches!(self.word(j).text.as_str(), ")" | ":"))?;
                let glyph = self.word(row[mark]).text.as_str();
                if mark == 0 || *symbol.get_or_insert(glyph) != glyph {
                    return None;
                }
                let x = self.word(row[mark]).bbox.x;
                if (x - *edge.get_or_insert(x)).abs() > 0.2 * self.em {
                    return None;
                }
                let side = &row[mark + 1..];
                if !side.is_empty() {
                    if !side
                        .iter()
                        .any(|&j| self.word(j).text.contains(|c: char| c.is_ascii_digit()))
                    {
                        return None;
                    }
                    labels += 1;
                }
            }
            if labels != 1 {
                return None;
            }
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut boundary = true;
        for (i, row) in self.rows.iter().enumerate() {
            if row.is_empty() {
                boundary = true;
                continue;
            }
            if boundary || dividers.contains(&i) {
                groups.push(Vec::new());
            }
            groups.last_mut()?.push(i);
            boundary = false;
        }
        Some(groups)
    }
}

// Reinterpret only whole, consecutively owned elements. Leave all header,
// footer and page-number slots in place. A partial match, an unexplained
// table or heading, or any unmatched source text cancels the change.
pub(super) fn refine(
    ctx: &Ctx,
    result: &mut PageResult,
    fonts: &[Font],
    nearby: &[&PageInput],
) -> Option<Vec<u32>> {
    if result.framed {
        return None;
    }
    let numbered = result.elements.iter().any(|e| {
        e.role == Role::Footer
            && (15..=128).contains(&e.words.len())
            && e.words.first().is_some_and(|&j| ctx.word(j).text == "1")
    });
    let sheet = if numbered {
        let sheet = Sheet::read(ctx.page, fonts)?;
        if !result
            .elements
            .iter()
            .any(|e| e.role == Role::Footer && e.words == sheet.marks)
        {
            return None;
        }
        sheet
    } else {
        // Numbered captions may have been read as a single borderless
        // table, including the margin. Do not scan ordinary pages here.
        if !Sheet::plain(ctx.page)
            || ctx
                .page
                .words
                .iter()
                .filter(|w| w.text == "-")
                .take(16)
                .count()
                < 16
        {
            return None;
        }
        if let Some(sheet) = Sheet::read(ctx.page, fonts) {
            // Require the same grid on a nearby page of dialogue before
            // separating numbers which are still in the reading flow.
            if !nearby.iter().any(|p| {
                p.number > ctx.page.number
                    && p.number - ctx.page.number <= 3
                    && Sheet::read(p, fonts)
                        .is_some_and(|next| sheet.same_grid(&next) && next.indent().is_some())
            }) {
                return None;
            }
            sheet
        } else {
            Sheet::cover(ctx.page, fonts, nearby)?
        }
    };
    let caption = sheet.captions();
    let is_caption = caption.is_some();
    if numbered && !is_caption && sheet.restore_entry(ctx, result, fonts, nearby).is_some() {
        return Some(Vec::new());
    }
    let groups = if numbered {
        caption.or_else(|| sheet.turns(fonts, nearby))?
    } else {
        caption?
    };
    let mut body: HashSet<u32> = sheet.rows.iter().flatten().copied().collect();
    let separate = !numbered && !sheet.marks.is_empty();
    if separate {
        body.extend(&sheet.marks);
    }
    let first = result
        .elements
        .iter()
        .position(|e| e.words.iter().any(|id| body.contains(id)))?;
    let last = result
        .elements
        .iter()
        .rposition(|e| e.words.iter().any(|id| body.contains(id)))?;
    let mut headings = Vec::new();
    let mut items = Vec::new();
    for e in &result.elements[first..=last] {
        // Column segmentation can strand a running head between two
        // halves of the first sentence. Keep it above the first row.
        // Header classification runs later. The element must fit
        // completely above the grid, even if still labelled as prose.
        if matches!(e.role, Role::Header | Role::Heading | Role::Paragraph)
            && !e.words.is_empty()
            && sheet.marks.first().is_some_and(|&id| {
                let y = ctx.word(id).bbox.y;
                e.bbox.bottom() < y && e.words.iter().all(|&j| ctx.word(j).bbox.bottom() < y)
            })
            && e.words.iter().all(|id| !body.contains(id))
        {
            items.push(e.clone());
            continue;
        }
        let allowed = match e.role {
            Role::Paragraph | Role::Code | Role::ListItem => true,
            Role::Table => {
                e.evidence == super::Evidence::Layout
                    && if is_caption {
                        sheet.caption_table(e)
                    } else {
                        sheet.exchange(&e.words)
                    }
            }
            Role::Heading => {
                if !is_caption && sheet.label_len(&e.words) != Some(e.words.len()) {
                    // Preserve a real section heading only when the rows
                    // selected below own precisely the same printed words.
                    headings.push(e);
                }
                true
            }
            _ => false,
        };
        if !allowed
            || e.image_asset.is_some()
            || e.source_figure.is_some()
            || e.words.is_empty()
            || !e.words.iter().all(|id| body.remove(id))
        {
            return None;
        }
    }
    if !body.is_empty() {
        return None;
    }
    let mut sections = Vec::new();
    for group in groups {
        let section = !is_caption && group.iter().all(|&i| sheet.section(&sheet.rows[i]));
        let lines = group
            .iter()
            .map(|&i| Line::build(ctx, sheet.rows[i].clone()))
            .collect::<Vec<_>>();
        let mut e = element(
            ctx.page.number,
            Role::Paragraph,
            union_all(lines.iter().map(|l| l.bbox)),
        );
        // Markdown ATX headings occupy a single logical line. Keep
        // the printed line breaks of dialogue and every source box.
        let join = if section { Join::Flow } else { Join::Lines };
        let reading = text::compose(ctx, &lines.iter().collect::<Vec<_>>(), join);
        e.words = lines.into_iter().flat_map(|l| l.words).collect();
        let expected = e
            .words
            .iter()
            .flat_map(|&i| ctx.word(i).text.chars())
            .filter(|c| !c.is_whitespace());
        if reading.hyphens_removed > 0
            || reading.hyphens_kept > 0
            || reading.text.lines().count() != if section { 1 } else { group.len() }
            || reading
                .text
                .chars()
                .filter(|c| !c.is_whitespace())
                .ne(expected)
        {
            return None;
        }
        e.font_size = sheet.em;
        e.text = reading.text;
        e.spans = reading.spans;
        if section {
            headings.retain(|h| !e.words.windows(h.words.len()).any(|run| run == h.words));
            sections.push(*e.words.first()?);
            e.role = Role::Heading;
            items.push(e);
        } else if let Some(i) = headings.iter().position(|h| h.words == e.words) {
            items.push(headings.remove(i).clone());
        } else {
            items.push(e);
        }
    }
    if !headings.is_empty() {
        return None;
    }
    result
        .flows
        .splice(first..=last, std::iter::repeat_n(u32::MAX, items.len()));
    result.elements.splice(first..=last, items);
    if separate {
        let bounds = union_all(sheet.marks.iter().map(|&id| ctx.word(id).bbox));
        let mut numbers = element(ctx.page.number, Role::Footer, bounds);
        numbers.text = super::plain(ctx, &sheet.marks);
        numbers.words = sheet.marks;
        result.elements.push(numbers);
        result.flows.push(u32::MAX);
    }
    Some(sections)
}
