//! Source-only chart inspection. Keep inferred series out of editable
//! blocks, printed-word inventories, publication and default Markdown.
mod geometry;
mod image_rows;
mod layout;
use layout::ChartPage;
pub use layout::LayoutCharts;
mod review;

use super::{Project, ProjectError, host, render};
use crate::parse;
use anyhow::{Context, Result, ensure};
use librarian_charts::{Chart, Source};
use librarian_core::layout::{Element, Font, PageInput, Rect, Role};
use schemars::JsonSchema;
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChartReport {
    schema: &'static str,
    source_blake3: String,
    revision: String,
    #[serde(flatten)]
    reading: PageReading,
}

#[derive(Debug, Serialize, JsonSchema)]
struct PageReading {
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
    /// Optional visual evidence for a single series of printed amounts.
    /// No vector geometry, inferred values or OCR are supplied by this pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    rendered_rows: Option<image_rows::Evidence>,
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
        rendered_rows: None,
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

// A page reader may temporarily remove marks to compare pixels. Each page
// gets a new document on the same original file. Clones share a seek offset,
// so each document must be dropped before the next page can be opened.
struct ChartFile {
    file: std::fs::File,
    stamp: Option<[u64; 5]>,
}

// Reading excludes material outside the prose flow. Page geometry and
// physical paint determine whether it is eligible for chart review.
#[derive(Default)]
struct Margin {
    outside: Vec<Rect>,
    vertical: Vec<u32>,
}
impl Margin {
    fn beyond_flow(w: librarian_core::locations::Withheld) -> Option<u32> {
        use librarian_core::locations::Reason;
        matches!(w.reason, Reason::HiddenElement | Reason::OutsidePage).then_some(w.word)
    }

    fn inspect(page: &mut PageInput, withheld: &[u32]) -> Option<Self> {
        let mut margin = Self::default();
        let frame = Rect::new(0., 0., page.width, page.height);
        for &id in withheld {
            let w = page.words.get_mut(id as usize)?;
            if w.hidden || w.excluded.is_some() {
                continue;
            }
            let r = w.bbox;
            if !r.finite() || r.w <= 0. || r.h <= 0. || !w.size.is_finite() || w.size <= 0. {
                return None;
            }
            if r.intersection_area(&frame) <= 0. {
                // Do not remove slots or change the original layout. Keep
                // the exclusion area for edge signs and clipped labels.
                margin.outside.push(r.grow(w.size.max(1.)));
                w.hidden = true;
            } else if w.rotated
                && matches!(w.quarter_turns, 1 | 3)
                && parse::chart_scene::usable_word(w)
                && r.x >= w.size
                && r.y >= w.size
                && r.right() + w.size <= page.width
                && r.bottom() + w.size <= page.height
            {
                margin.vertical.push(id);
            } else {
                return None;
            }
        }
        Some(margin)
    }
    fn clear(&self, reading: &PageReading) -> bool {
        self.outside
            .len()
            .saturating_mul(reading.observations.len())
            <= 1_000_000
            && reading.observations.iter().all(|ob| {
                self.outside
                    .iter()
                    .all(|r| ob.bbox.grow(1.).intersection_area(r) <= 0.)
            })
    }
}

impl ChartFile {
    fn open(project: &Project, check: impl FnMut() -> Result<()>) -> Result<Self> {
        let mut file = super::storage::regular(&project.dir.join("source.pdf"))?;
        let stamp = render::file_stamp(&file);
        ensure!(
            crate::export::checked_stream_digest(&mut file, check)?
                == project.version.source_blake3,
            ProjectError::Stale
        );
        Ok(Self { file, stamp })
    }

    fn reader(&mut self) -> Result<std::fs::File> {
        use std::io::Seek;
        self.file.rewind()?;
        Ok(self.file.try_clone()?)
    }

    fn finish(self, project: &Project, check: impl FnMut() -> Result<()>) -> Result<()> {
        self.finish_file(
            &project.dir.join("source.pdf"),
            &project.version.source_blake3,
            check,
        )
    }

    fn finish_file(
        mut self,
        path: &Path,
        expected: &str,
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<()> {
        use std::io::Seek;
        // Recheck the bytes that supplied the charts, even if a different
        // file now occupies the name. Check the name independently.
        self.file.rewind()?;
        ensure!(
            crate::export::checked_stream_digest(&mut self.file, &mut check)? == expected,
            ProjectError::Stale
        );
        let mut named = super::storage::regular(path)?;
        if let Some(stamp) = self.stamp {
            ensure!(
                render::file_stamp(&named) == Some(stamp),
                ProjectError::Stale
            );
        } else {
            ensure!(
                crate::export::checked_stream_digest(&mut named, &mut check)? == expected,
                ProjectError::Stale
            );
        }
        check()
    }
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
        let page = self.chart_page(page)?;
        self.with_current(false, host::check)?;
        let mut source = ChartFile::open(self, host::check)?;
        let report = self.chart_from_capture(
            page,
            series,
            &mut source,
            parse::pdfium(library, None)?,
            host::check,
        )?;
        self.with_current(false, || source.finish(self, host::check))?;
        Ok(report)
    }

    fn chart_page(&self, page: u32) -> Result<(usize, &PageInput)> {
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
        Ok((i, p))
    }

    fn chart_from_capture(
        &self,
        (_, p): (usize, &PageInput),
        series: bool,
        source: &mut ChartFile,
        engine: pdfium_render::prelude::Pdfium,
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<ChartReport> {
        let page = p.number;
        let input = &self.map.input;
        let pdf = engine.load_pdf_from_reader(source.reader()?, None)?;
        ensure!(
            usize::try_from(pdf.pages().len())? == input.pages.len(),
            ProjectError::Stale
        );
        ensure!(
            parse::chart_scene::eligible(p),
            "This page cannot support native chart inspection"
        );
        // Preserve the original capture and its slot numbering. Only the
        // private copy receives the new survey and off-page exclusions.
        let mut capture = p.clone();
        // A rotated header can already have a visible role. Inspect
        // omitted words using the same partition as a saved layout.
        let elements = self
            .map
            .blocks
            .iter()
            .map(|b| &b.element)
            .filter(|e| e.page == page);
        let omitted = librarian_core::locations::withheld_on_page(p, elements.clone())
            .map_err(anyhow::Error::msg)?;
        ensure!(
            !omitted
                .iter()
                .any(|w| matches!(w.reason, librarian_core::locations::Reason::HiddenLayer)),
            "Cannot inspect a chart with an unresolved hidden layer"
        );
        let nonflow = omitted
            .into_iter()
            .filter_map(Margin::beyond_flow)
            .collect::<Vec<_>>();
        let margin = Margin::inspect(&mut capture, &nonflow)
            .context("Could not confirm chart label positions on this page")?;
        ensure!(
            parse::chart_scene::check_chart_page(&pdf, &mut capture, &margin.vertical, &mut check)
                .context("Could not verify visible chart labels on this page")?,
            "Could not confirm the source frame and visible print on this page"
        );
        let pdf = if margin.vertical.is_empty() {
            pdf
        } else {
            drop(pdf);
            check()?;
            engine.load_pdf_from_reader(source.reader()?, None)?
        };
        let tables: Vec<_> = elements.filter(|e| e.role == Role::Table).collect();
        let reading = read_chart_page(&pdf, &capture, &input.fonts, &tables, series, &mut check)?;
        ensure!(
            margin.clear(&reading),
            "Could not separate chart labels from print beyond the page"
        );
        Ok(ChartReport {
            schema: "librarian.chart_review.v1",
            source_blake3: self.version.source_blake3.clone(),
            revision: self.version.revision.clone(),
            reading,
        })
    }
}

// Common inspection path. The caller binds the geometry to the current
// source and drops the entire private PDF after inspecting this page.
fn read_chart_page(
    pdf: &pdfium_render::prelude::PdfDocument<'_>,
    p: &PageInput,
    fonts: &[Font],
    tables: &[&Element],
    series: bool,
    mut check: impl FnMut() -> Result<()>,
) -> Result<PageReading> {
    let page = p.number;
    let i = page.checked_sub(1).context("Page numbers start at one")?;
    let parse::chart_scene::SurveyPage {
        mut charts,
        mut rejected,
        scene,
        gaps,
    } = parse::chart_scene::read_page(pdf, p, fonts, tables)?;
    let mut bars = geometry::Survey {
        page: p,
        scene: &scene,
        coverage: gaps.regions(),
        opaque_backdrops: &gaps.opaque_backdrops,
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
    let retry = if rejected == 0 {
        check()?;
        image_rows::candidate(&scene, p, tables, &charts, &render)
    } else {
        None
    };
    let uses = citation_counts(p, &mut charts);
    for chart in charts {
        check()?;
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
    if !slots.is_empty() && parse::chart_scene::inspect_ink(pdf, p, &slots, &mut check).is_err() {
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
    // Reuse the original glyph-visibility check on the proposed percentage
    // slots. It must be the last inspection on this disposable PDF.
    if slots.is_empty()
        && rejected == 0
        && let Some(mut extra) = retry
        && let Some(proposal) = extra.region.experimental.as_mut()
        && bars.clear_overlays(&proposal.unverified_series).is_ok()
        // No calibrated scale may be claimed for painted rows.
        && let Some(unscaled @ geometry::Check::Unavailable { reason: geometry::Reason::Scale })
            = bars.check(&proposal.unverified_series, &render)
        && parse::chart_scene::inspect_ink(pdf, p, &extra.amounts, &mut check).is_ok()
    {
        if series {
            proposal.bar_check = Some(unscaled);
        } else {
            extra.region.experimental = None;
        }
        observations.clear();
        observations.push(extra.region);
    }
    check()?;
    Ok(PageReading {
        page,
        width: p.width,
        height: p.height,
        vector_shapes: scene.shapes.len(),
        image_regions: scene.images.len(),
        observations,
        rejected,
    })
}

// Count the actual compact series representation before publishing the note.
// Storing typed reports avoids a second JSON parse, which can change the low
// bits of a measurement. The same serializer handles saved and one-use reads.
struct ReportBudget(usize);

impl std::io::Write for ReportBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(bytes.len())
            .ok_or(std::io::ErrorKind::WriteZero)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl super::Import<'_> {
    /// Keep optional chart readings in the receipt. The note is produced by
    /// the ordinary transcript writer from exactly the same private snapshot.
    pub fn transcript_with_charts(
        &self,
        engine: super::Engine,
        stop: &std::sync::atomic::AtomicBool,
        pages: &[u32],
        series: bool,
    ) -> Result<(super::Transcript, Vec<ChartReport>)> {
        if pages.is_empty() {
            ensure!(!series, "Select a chart page for experimental series");
            return Ok((self.transcript(engine, stop)?, Vec::new()));
        }
        let mut unique = BTreeSet::new();
        ensure!(
            pages.iter().all(|&p| p > 0 && unique.insert(p)),
            "Chart pages must be unique and start at one"
        );
        let mut reports = Vec::new();
        let transcript = self.transcript_checked(engine, stop, |project, report| {
            ensure!(
                pages.iter().all(|&p| p as usize <= report.pages),
                "Chart page outside this PDF"
            );
            let check = || {
                super::check_stop(stop)?;
                host::check()
            };
            check()?;
            let selected = pages.iter()
                .map(|&page| project.chart_page(page)
                    .with_context(|| format!("Could not select chart page {page}")))
                .collect::<Result<Vec<_>>>()?;
            let mut source = ChartFile::open(project, check)?;
            // Two brackets and one comma between adjacent reports.
            let mut sink = ReportBudget(
                (4_usize << 20).checked_sub(selected.len() + 1)
                    .context("Too many chart pages for a single receipt")?
            );
            for page in selected {
                check()?;
                let reading = project.chart_from_capture(
                    page, series, &mut source, parse::pdfium(self.library, self.pdfium)?, check,
                ).with_context(|| format!("Could not inspect chart page {}", page.1.number))?;
                check()?;
                serde_json::to_writer(&mut sink, &reading)
                    .context("Cannot fit chart reports in 4 MiB. Select fewer pages or inspect a saved project.")?;
                reports.push(reading);
            }
            source.finish(project, check)?;
            report.receipt["markdown_blake3"] = blake3::hash(report.markdown.as_bytes()).to_hex().as_str().into();
            Ok(())
        })?;
        Ok((transcript, reports))
    }
}
