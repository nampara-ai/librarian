//! A second reading of a printed financial schedule. Require repeated
//! numeric columns and a ruled heading. Keep every proposal separate from
//! the parsed tables. No keys, dictionary of issuers or sums guide layout.
use super::{Report, amounts};
use crate::layout::{Origin, PageInput, Rect};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod body;
mod headers;

const MAX_COLS: usize = 64;
const NEED: &str = "Schedule checks require positioned PDF pages from parse --words";

#[derive(Serialize, JsonSchema)]
pub struct ScheduleCheck {
    pub page: u32,
    /// Candidate addresses for comparison with the original, never replacements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<Schedule>,
    /// Page-level vetoes, coverage gaps and cautions.
    pub review: BTreeSet<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct Schedule {
    /// Nearby source lines above the ruled heading. These may include units.
    pub context: Vec<PrintedText>,
    /// Each physical heading occurs once. Columns refer to entries in this list.
    pub headings: Vec<PrintedText>,
    pub columns: Vec<PrintedColumn>,
    pub rows: Vec<PrintedRow>,
}

#[derive(Serialize, JsonSchema)]
pub struct PrintedText {
    pub text: String,
    /// Zero-based word positions on this page, in visual order.
    pub words: Vec<u32>,
}

#[derive(Serialize, JsonSchema)]
pub struct PrintedColumn {
    pub left: f32,
    pub right: f32,
    /// Zero-based indices into headings, from outermost to innermost.
    pub path: Vec<u32>,
}

#[derive(Serialize, JsonSchema)]
pub struct PrintedRow {
    /// Source lines on the label side since the previous row or heading.
    /// These may identify a section or continue a label. No inferred nesting.
    pub lead_in: Vec<PrintedText>,
    pub label: PrintedText,
    /// Left to right. A missing slot carries no value.
    pub slots: Vec<Option<PrintedSlot>>,
}

#[derive(Serialize, JsonSchema)]
pub struct PrintedSlot {
    pub word: u32,
    /// Source token including any sign or punctuation.
    pub text: String,
    /// Dots, dashes and other placeholders have no numeric interpretation.
    pub marker: bool,
    /// Small raised token in front of the figure. Check its meaning on the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raised_prefix: Option<PrintedText>,
}

#[derive(Clone, Copy)]
struct Mark<'a> {
    id: u32,
    text: &'a str,
    left: f32,
    right: f32,
    y: f32,
    baseline: f32,
    em: f32,
}
impl Mark<'_> {
    fn x(&self) -> f32 {
        (self.left + self.right) * 0.5
    }
}
// For each numeric column, broadest group to leaf, preserving word order at each level.
struct Heading {
    levels: Vec<Vec<Vec<u32>>>,
    edges: Vec<f32>,
    first_line: usize,
    last_line: usize,
}

// Collect only the compact summaries of previous pages. A second full
// transcript in memory would make this option impractical on a long PDF.
struct Evaluated {
    check: ScheduleCheck,
    width: f32,
    height: f32,
    words: usize,
}

#[derive(Deserialize)]
struct Positioned {
    #[serde(deserialize_with = "evaluate_pages")]
    pages: Vec<Evaluated>,
}

fn evaluate_pages<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<Evaluated>, D::Error> {
    struct Scan;
    impl<'de> serde::de::Visitor<'de> for Scan {
        type Value = Vec<Evaluated>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list of positioned pages")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut work = 8_000_000usize;
            let mut slots = 500_000usize;
            let mut result = Vec::new();
            while let Some(page) = seq.next_element::<PageInput>()? {
                let cost = page.words.len() + page.rules.len() + 1;
                super::charge(&mut work, cost).map_err(serde::de::Error::custom)?;
                let mut review = BTreeSet::new();
                let candidate = match inspect(&page, &mut review, &mut slots) {
                    Ok(table) => Some(table),
                    Err(reason) => {
                        review.insert(reason.to_owned());
                        None
                    }
                };
                let check = ScheduleCheck {
                    page: page.number,
                    candidate,
                    review,
                };
                result.push(Evaluated {
                    check,
                    width: page.width,
                    height: page.height,
                    words: page.words.len(),
                });
            }
            Ok(result)
        }
    }
    input.deserialize_seq(Scan)
}

pub(super) fn attach(report: &mut Report, bytes: &[u8]) -> Result<(), &'static str> {
    if report.format != "pdf" {
        return Err(NEED);
    }
    let Positioned { pages } = serde_json::from_slice(bytes).map_err(|_| NEED)?;
    let mut by_id: BTreeMap<_, _> = report.pages.iter().map(|s| (s.number, s)).collect();
    if pages.len() != by_id.len() || pages.is_empty() {
        return Err(NEED);
    }
    let mut checks = Vec::with_capacity(pages.len());
    for page in pages {
        let summary = by_id.remove(&page.check.page).ok_or(NEED)?;
        if summary.words as usize != page.words
            || summary.width != page.width
            || summary.height != page.height
        {
            return Err(NEED);
        }
        checks.push(page.check);
    }
    report.schedule_checks = Some(checks);
    Ok(())
}

fn quote(page: &PageInput, ids: Vec<u32>) -> PrintedText {
    let text = ids
        .iter()
        .map(|&id| page.words[id as usize].text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    PrintedText { text, words: ids }
}

fn lines(page: &PageInput) -> Result<Vec<Vec<Mark<'_>>>, &'static str> {
    if page.words.len() > 20_000
        || page.rules.len() > 20_000
        || page.words.len() * page.rules.len() > 16_000_000
    {
        return Err("page_limit");
    }
    let [a, b, c, d, e, f] = page.pdf_to_view.ok_or("missing_transform")?;
    let det = a * d - b * c;
    if ![a, b, c, d, e, f, det].iter().all(|x| x.is_finite()) || det.abs() < 1e-8 {
        return Err("invalid_geometry");
    }
    if page.unopened
        || page.blank_text_preview
        || page.bad_chars != 0
        || page.omitted_printable_widgets.unwrap_or_default() != 0
        || page.omitted_clipped_runs.is_some()
        || page.clip_reading.is_some()
        || page
            .overlays
            .as_ref()
            .is_some_and(|v| !v.complete || !v.items.is_empty())
        || !page.images.is_empty()
        || !page.raster_regions.is_empty()
    {
        return Err("unsupported_page");
    }
    if !page.width.is_finite()
        || !page.height.is_finite()
        || page.width <= 0.
        || page.height <= 0.
        || page.width > 1e6
        || page.height > 1e6
        || page.rules.iter().any(|r| {
            !r.finite()
                || r.w < 0.
                || r.h < 0.
                || r.x < -1.
                || r.y < -1.
                || r.right() > page.width + 1.
                || r.bottom() > page.height + 1.
        })
    {
        return Err("invalid_geometry");
    }
    let mut points = Vec::new();
    for (id, w) in page.words.iter().enumerate() {
        let r = w.bbox;
        if w.origin != Origin::Native
            || w.hidden
            || w.excluded.is_some()
            || w.rotated
            || w.quarter_turns != 0
            || w.leftward
            || w.marks.strikeout
            || !w.tabular_digits.is_empty()
            || w.text.len() > 512
            || w.text.trim().is_empty()
            || w.text.chars().any(|c| {
                c.is_control()
                    || matches!(c,'\u{fffd}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return Err("unsupported_words");
        }
        if !w.baseline.is_finite()
            || w.baseline < 0.
            || w.baseline > page.height + w.size
            || !r.finite()
            || r.w <= 0.
            || r.h <= 0.
            || r.x < -0.1
            || r.y < -0.1
            || r.right() > page.width + 0.1
            || r.bottom() > page.height + 0.1
            || !(1.0..=256.).contains(&w.size)
        {
            return Err("invalid_geometry");
        }
        points.push(Mark {
            id: id as u32,
            text: w.text.trim(),
            left: r.x,
            right: r.right(),
            y: r.y + r.h * 0.5,
            em: w.size,
            baseline: w.baseline,
        });
    }
    points.sort_by(|a, b| {
        a.y.total_cmp(&b.y)
            .then(a.left.total_cmp(&b.left))
            .then(a.id.cmp(&b.id))
    });
    let mut lines: Vec<Vec<Mark<'_>>> = Vec::new();
    for w in points {
        // Bound the whole line as well as each gap. Otherwise a run of
        // slightly staggered words can bridge two distinct rows.
        if let Some(line) = lines.last_mut()
            && let Some(v) = line.last()
            && w.y - v.y <= 0.32 * w.em.max(v.em)
            && w.y - line[0].y <= 0.62 * w.em.max(line[0].em)
        {
            line.push(w);
        } else {
            if lines.len() >= 1500 {
                return Err("line_limit");
            }
            lines.push(vec![w]);
        }
    }
    for line in &mut lines {
        line.sort_by(|a, b| a.left.total_cmp(&b.left).then(a.id.cmp(&b.id)));
    }
    Ok(lines)
}

// A page supplies no more than one reading. A change of heading or a break
// in the column positions ends it. Do not carry periods across the break.
fn inspect(
    page: &PageInput,
    review: &mut BTreeSet<String>,
    slots: &mut usize,
) -> Result<Schedule, &'static str> {
    let mut lines = lines(page)?;
    let mut rows = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| body::row(l, i))
        .collect::<Vec<_>>();
    let grid = body::find(&rows, &lines).ok_or("no_stable_columns")?;
    let head = headers::read(
        &lines,
        &page.rules,
        grid.start,
        &grid.xs,
        grid.em,
        grid.y,
        -1.,
    )
    .ok_or("no_printed_heading")?;
    if body::wrapped(&mut lines[grid.start..], &page.rules, &head.edges, grid.em) {
        rows = lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| body::row(l, i))
            .collect();
        review.insert("wrapped_label".to_owned());
    }
    let mut headings = Vec::new();
    let mut lookup = BTreeMap::<Vec<u32>, u32>::new();
    let mut columns = Vec::new();
    let mut unique_paths = BTreeSet::new();
    for (j, levels) in head.levels.into_iter().enumerate() {
        let mut path = Vec::new();
        let mut names = Vec::new();
        for ids in levels {
            let index = *lookup.entry(ids.clone()).or_insert_with(|| {
                let i = headings.len() as u32;
                headings.push(quote(page, ids));
                i
            });
            path.push(index);
            names.push(headings[index as usize].text.to_lowercase());
        }
        if path.is_empty() || !unique_paths.insert(names) {
            return Err("ambiguous_heading");
        }
        columns.push(PrintedColumn {
            left: head.edges[j],
            right: head.edges[j + 1],
            path,
        });
    }
    let mut labels = BTreeSet::new();
    let mut output = Vec::new();
    let mut complete = 0;
    let mut last = None::<(usize, f32)>;
    for r in rows.iter().filter(|r| r.index >= grid.start) {
        let from = last.map_or(head.last_line, |(i, _)| i) + 1;
        let prior = &lines[from..r.index];
        if last.is_some_and(|(_, prev)| r.y - prev > grid.em * 6.0)
            || prior
                .iter()
                .flatten()
                .any(|m| m.right > head.edges[0] + 0.15 * grid.em)
        {
            review.insert("body_break".into());
            break;
        }
        super::charge(slots, columns.len()).map_err(|_| "slot_limit")?;
        let Some(mut row) = body::project(r, page, &lines[r.index], &head.edges, grid.em) else {
            review.insert("unresolved_row".into());
            break;
        };
        row.lead_in = prior
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| quote(page, l.iter().map(|w| w.id).collect()))
            .collect();
        if row
            .slots
            .iter()
            .flatten()
            .any(|s| s.raised_prefix.is_some())
        {
            review.insert("raised_prefix".to_owned());
        }
        last = Some((r.index, r.y));
        if row.slots.iter().all(Option::is_some) {
            complete += 1;
        }
        if !labels.insert(row.label.text.to_lowercase()) {
            review.insert("repeated_label".into());
        }
        output.push(row);
    }
    if complete < 3 {
        return Err("insufficient_rows");
    }
    // The whole-page vote only locates a possible grid. Confirm support
    // within this reading, before another panel or footnote can contribute.
    let first = rows.partition_point(|r| r.index < grid.start);
    let local = body::find(&rows[first..first + output.len()], &lines)
        .ok_or("insufficient_local_support")?;
    if local.xs.len() != columns.len()
        || local
            .xs
            .iter()
            .zip(&columns)
            .any(|(&x, c)| x <= c.left || x >= c.right)
    {
        return Err("ambiguous_columns");
    }
    let context = lines[head.first_line.saturating_sub(6)..head.first_line]
        .iter()
        .filter(|l| l.len() <= 22 && l.iter().map(|m| m.text.len()).sum::<usize>() <= 256)
        .map(|l| quote(page, l.iter().map(|w| w.id).collect()))
        .collect();
    review.insert("compare_with_source".into());
    if page.number > 1 {
        review.insert("check_prior_page_context".into());
    }
    Ok(Schedule {
        context,
        headings,
        columns,
        rows: output,
    })
}
