//! Source-only chart inspection. Keep inferred series out of editable
//! blocks, printed-word inventories, publication and default Markdown.
mod geometry;
mod review;

use super::{Project, ProjectError, host, render};
use crate::parse;
use anyhow::{Context, Result, ensure};
use librarian_charts::{Chart, Source};
use librarian_core::layout::{PageInput, Rect, Role};
use schemars::JsonSchema;
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChartReport {
    schema: &'static str,
    source_blake3: String,
    revision: String,
    page: u32,
    width: f32,
    height: f32,
    /// Supported vector shapes collected before the reader proposes charts.
    vector_shapes: usize,
    /// Image regions reported by the original page inventory.
    image_regions: usize,
    /// Page points, top-left origin. Word slots index the original page.
    observations: Vec<ChartRegion>,
    /// An empty report never establishes absence of charts.
    rejected: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
struct ChartRegion {
    bbox: Rect,
    words: Vec<PrintedWord>,
    /// Counts refer to proposed positions, without asserting their meaning.
    cited: usize,
    /// Proposed point values from the drawing. This count includes
    /// unverified positions and says nothing about independent support.
    measured: usize,
    /// Count of painted candidates, not a count of data points.
    #[serde(skip_serializing_if = "Option::is_none")]
    marker_shapes: Option<usize>,
    unresolved: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    experimental: Option<Proposal>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct PrintedWord {
    slot: u32,
    bbox: Rect,
    text: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum SeriesStatus {
    /// At least one interpreted number. Check all assignments visually.
    Proposed,
    /// Marker candidates only. There are no numeric readings.
    MarksOnly,
    /// The drawing has no usable series values.
    NoValues,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Proposal {
    series_status: SeriesStatus,
    warning: &'static str,
    unverified_series: Chart,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unit_evidence: Vec<UnitEvidence>,
    /// Optional check against the original page. No change to the
    /// proposed values, including when the reading disagrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    bar_check: Option<geometry::Check>,
}

/// An occurrence of unit or scale notation in the original print. A
/// mention in a heading is deliberately not assigned to a series.
#[derive(Debug, Serialize, JsonSchema)]
struct UnitEvidence {
    at: UnitLocation,
    /// Literal substring of the cited text. No unit conversion.
    unit: String,
    words: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
enum UnitLocation {
    Value { series: usize, category: usize },
    Tick { axis: usize },
    AxisTitle { axis: usize },
    SeriesName { series: usize },
    SeriesGroup { series: usize },
    Title,
}

// Empty labels cannot establish compatibility between two explicit
// scales. Check all three possible forms (prefix, suffix, both) in a
// single axis, or in a single series if the axis is unknown.
#[derive(Default, Clone)]
struct Notation(Vec<librarian_charts::Style>);

impl Notation {
    fn add(&mut self, mut style: librarian_charts::Style) -> Option<()> {
        style
            .suffix
            .truncate(style.suffix.trim_end_matches(['*', '†', '.']).len());
        if style.prefix.is_empty() && style.suffix.is_empty() {
            return Some(());
        }
        if !style.allows(&style) || !self.0.iter().all(|s| s.allows(&style)) {
            return None;
        }
        if !self
            .0
            .iter()
            .any(|s| s.prefix == style.prefix && s.suffix == style.suffix)
        {
            self.0.push(style);
        }
        Some(())
    }
}

fn printed_units(chart: &Chart, page: &PageInput) -> Option<Vec<UnitEvidence>> {
    use UnitLocation::*;
    let mut out = Vec::new();
    let mut collect = |at: UnitLocation, words: &[u32], unit: &str| {
        if words.is_empty() || unit.is_empty() || unit.len() > 64 {
            return;
        }
        // A number and its mark can be separate native words. Cite the
        // complete number for a value and the single printed tick for a tick.
        if words
            .iter()
            .any(|&i| page.words[i as usize].text.contains(unit))
        {
            out.push(UnitEvidence {
                at,
                unit: unit.to_string(),
                words: words.to_vec(),
            });
        }
    };
    let mut heading = |at: UnitLocation, label: Option<&librarian_charts::Label>| {
        let Some(label) = label else { return };
        for (pos, &id) in label.words.iter().enumerate() {
            let text = page.words[id as usize].text.trim();
            let token = text.trim_matches(['(', ')', '[', ']', ',', '.', ';', ':']);
            // A category like “top 10%” is not a declaration of units.
            if text.chars().any(char::is_numeric) {
                continue;
            }
            let marker = if text.ends_with("(%)") {
                "%"
            } else if matches!(
                token,
                "%" | "‰"
                    | "$"
                    | "£"
                    | "€"
                    | "¥"
                    | "₹"
                    | "₩"
                    | "₽"
                    | "USD"
                    | "EUR"
                    | "GBP"
                    | "CNY"
                    | "INR"
                    | "CHF"
                    | "RMB"
                    | "JPY"
            ) || matches!(
                token.to_ascii_lowercase().as_str(),
                "percent"
                    | "percentage"
                    | "percentages"
                    | "thousand"
                    | "thousands"
                    | "million"
                    | "millions"
                    | "billion"
                    | "billions"
                    | "trillion"
                    | "trillions"
                    | "bps"
                    | "dollars"
                    | "euros"
            ) {
                token
            } else {
                continue;
            };
            if !text.contains('(')
                && pos > 0
                && page.words[label.words[pos - 1] as usize]
                    .text
                    .trim_end()
                    .ends_with(char::is_numeric)
            {
                continue;
            }
            collect(at, &[id], marker);
        }
    };
    heading(Title, chart.title.as_ref());
    for (axis, a) in chart.axes.iter().enumerate() {
        heading(AxisTitle { axis }, a.title.as_ref());
    }
    for (series, s) in chart.series.iter().enumerate() {
        heading(SeriesName { series }, s.name.as_ref());
        heading(SeriesGroup { series }, s.group.as_ref());
    }

    let mut seen = vec![Notation::default(); chart.axes.len()];
    let mut notation = |scope: &mut Notation, at, words: &[u32], text: &str| {
        let style = librarian_charts::printed_notation(text)?;
        collect(at, words, &style.prefix);
        collect(at, words, style.suffix.trim_end_matches(['*', '†', '.']));
        scope.add(style)
    };
    for (axis, a) in chart.axes.iter().enumerate() {
        let scope = &mut seen[axis];
        scope.add(a.style.clone())?;
        let mut rest = a.words.as_slice();
        if a.tick_lengths.is_empty() {
            for &id in rest {
                notation(scope, Tick { axis }, &[id], &page.words[id as usize].text)?;
            }
        } else {
            for &len in &a.tick_lengths {
                if len == 0 {
                    return None;
                }
                let (words, tail) = rest.split_at_checked(len)?;
                rest = tail;
                // Preserve the boundaries between separately printed
                // numbers. Only join words belonging to the same tick.
                let text = words
                    .iter()
                    .map(|&id| page.words[id as usize].text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                notation(scope, Tick { axis }, words, &text)?;
            }
            if !rest.is_empty() {
                return None;
            }
        }
    }
    for (series, s) in chart.series.iter().enumerate() {
        let mut unbound = Notation::default();
        let scope = match s.axis_index {
            Some(i) => seen.get_mut(i)?,
            None => &mut unbound,
        };
        for (category, value) in s.values.iter().enumerate() {
            if let Some(v) = value
                && v.source == Source::Printed
            {
                notation(scope, Value { series, category }, &v.words, &v.text)?;
            }
        }
    }
    Some(out)
}

// A printed value needs its own source words across the whole page.
// A second occurrence as a tick, caption, key or other value defeats
// that claim. Shared labels can still be used as labels.
fn citation_counts(page: &PageInput, charts: &mut [Chart]) -> Vec<u8> {
    let mut counts = vec![0u8; page.words.len()];
    for chart in charts {
        chart.revise_citations(|slots| {
            for &slot in slots.iter() {
                if let Some(n) = counts.get_mut(slot as usize) {
                    *n = n.saturating_add(1);
                }
            }
        });
    }
    counts
}

fn region(page: &PageInput, mut chart: Chart, series: bool, uses: &[u8]) -> Option<ChartRegion> {
    let f = chart.frame;
    let bbox = Rect::from_edges(f.x0, f.y0, f.x1, f.y1);
    if !bbox.finite()
        || bbox.x < 0.
        || bbox.y < 0.
        || bbox.right() > page.width
        || bbox.bottom() > page.height
    {
        return None;
    }
    // Visit nested references too. Top-level references alone do not
    // guarantee that a label, tick or printed numeral has a valid owner.
    let mut all = BTreeSet::new();
    chart.revise(|ids| all.extend(ids.iter().copied()));
    let mut words = Vec::with_capacity(all.len());
    for slot in all {
        let w = page.words.get(slot as usize)?;
        if !parse::chart_scene::usable_word(w) {
            return None;
        }
        words.push(PrintedWord {
            slot,
            bbox: w.bbox,
            text: w.text.clone(),
        });
    }
    // Match the proposed display string against its own cited slots,
    // retaining decimal punctuation, signs and units. The association
    // with a series or axis remains a proposal, even on an exact match.
    let mut cited = 0;
    let mut measured = 0;
    let mut unresolved = 0;
    let mut ungrounded = false;
    for v in chart.series.iter().flat_map(|s| &s.values) {
        let Some(v) = v else {
            unresolved += 1;
            continue;
        };
        if let Some(bar) = &v.bar {
            let f = bar.frame;
            let rect = Rect::from_edges(f.x0, f.y0, f.x1, f.y1);
            if !rect.finite()
                || f.x0 < 0.
                || f.y0 < 0.
                || f.x1 < f.x0
                || f.y1 < f.y0
                || f.x1 > page.width
                || f.y1 > page.height
            {
                return None;
            }
        }
        match v.source {
            Source::Measured => measured += 1,
            Source::Printed => {
                let exact = !v.words.is_empty()
                    && v.words.iter().all(|&i| uses.get(i as usize) == Some(&1))
                    && v.words
                        .iter()
                        .flat_map(|&i| page.words[i as usize].text.chars())
                        .filter(|c| !c.is_whitespace())
                        .eq(v.text.chars().filter(|c| !c.is_whitespace()));
                if exact {
                    cited += 1;
                } else {
                    ungrounded = true;
                    unresolved += 1;
                }
            }
        }
    }
    // Preserve the region and original citations on a unit conflict.
    let units = if series && !ungrounded && chart.consistent_print() {
        printed_units(&chart, page)
    } else {
        None
    };
    Some(ChartRegion {
        bbox, words, cited, measured, unresolved,
        marker_shapes: (!chart.markers.is_empty()).then_some(chart.markers.len()),
        experimental: units.map(|unit_evidence| Proposal {
            series_status: if measured + cited > 0 {
                SeriesStatus::Proposed
            } else if !chart.markers.is_empty() {
                SeriesStatus::MarksOnly
            } else {
                SeriesStatus::NoValues
            },
            warning: "Research only. Measured points are estimates. Marker shapes may overlap and need not represent observations. Labels, series, units and axes require visual review. Never use proposed values as a transcript.",
            unit_evidence,
            unverified_series: chart,
            bar_check: None,
        }),
    })
}

impl Project {
    /// Inspect original marks on one unedited source page. Never mutate
    /// or open a second project. Recheck the snapshot before returning.
    pub fn inspect_charts(
        &self,
        library: &Path,
        page: u32,
        revision: &str,
        series: bool,
    ) -> Result<ChartReport> {
        host::check()?;
        ensure!(revision == self.version.revision, ProjectError::Stale);
        ensure!(
            self.version.sequence == 0,
            "Chart inspection requires the original unedited capture"
        );
        let i = page.checked_sub(1).context("Page numbers start at one")? as usize;
        let input = &self.map.input;
        let p = input.pages.get(i).context("Page outside this PDF")?;
        ensure!(
            p.number == page && self.map.source.blake3 == self.version.source_blake3,
            ProjectError::Stale
        );
        ensure!(
            !render::sensitive(p),
            "Chart inspection is unavailable on a page with publication holds"
        );
        self.with_current(false, host::check)?;
        let engine = parse::pdfium(library, None)?;
        let pdf = self.pdf(&engine)?;
        ensure!(
            usize::try_from(pdf.pages().len())? == input.pages.len(),
            ProjectError::Stale
        );
        let tables: Vec<_> = self
            .map
            .blocks
            .iter()
            .map(|b| &b.element)
            .filter(|e| e.role == Role::Table && e.page == page)
            .collect();
        let parse::chart_scene::SurveyPage {
            mut charts,
            mut rejected,
            scene,
            gaps,
        } = parse::chart_scene::read_page(&pdf, p, &input.fonts, &tables)?;
        let mut bars = geometry::Survey {
            page: p,
            scene: &scene,
            coverage: gaps.regions(),
            first_opaque_fill: gaps.first_opaque_fill,
            opaque_strokes: &gaps.opaque_strokes,
            budget: 4_000_000,
        };
        let pictures = std::cell::OnceCell::new();
        let render = || {
            pictures
                .get_or_init(|| {
                    let input = pdf.pages().get(i32::try_from(i).ok()?).ok()?;
                    let read = |target| {
                        parse::render_target(&input, target)
                            .ok()
                            .map(|p| p.into_rgb8())
                    };
                    Some([read(1500)?, read(2400)?])
                })
                .as_ref()
        };
        let mut observations = Vec::new();
        let uses = citation_counts(p, &mut charts);
        for chart in charts {
            host::check()?;
            if let Some(mut accepted) = region(p, chart, series, &uses) {
                if let Some(proposal) = accepted.experimental.as_mut() {
                    proposal.bar_check = bars.check(&proposal.unverified_series, &render);
                }
                observations.push(accepted);
            } else {
                rejected += 1;
            }
        }
        // Calibrate only if each tick glyph contributes visible ink.
        // Check all proposed panels under a single page budget. Even on
        // an inspection or restoration failure discard this private PDF
        // before returning the original, explicitly unmeasured proposals.
        let mut slots = BTreeSet::new();
        for o in &observations {
            if let Some(geometry::Check::Estimated { ticks, .. }) =
                o.experimental.as_ref().and_then(|p| p.bar_check.as_ref())
            {
                slots.extend(ticks.iter().map(|t| t.slot));
            }
        }
        if !slots.is_empty()
            && parse::chart_scene::inspect_ink(&pdf, p, &slots, &mut host::check).is_err()
        {
            for o in &mut observations {
                if let Some(proposal) = o.experimental.as_mut()
                    && matches!(proposal.bar_check, Some(geometry::Check::Estimated { .. }))
                {
                    proposal.bar_check = Some(geometry::Check::Unavailable {
                        reason: geometry::Reason::TickInk,
                    });
                }
            }
        }
        drop(pdf);
        self.with_current(false, || {
            self.verified_source()?;
            host::check()
        })?;
        Ok(ChartReport {
            schema: "librarian.chart_review.v1",
            source_blake3: self.version.source_blake3.clone(),
            revision: revision.to_owned(),
            page,
            width: p.width,
            height: p.height,
            vector_shapes: scene.shapes.len(),
            image_regions: scene.images.len(),
            observations,
            rejected,
        })
    }
}
