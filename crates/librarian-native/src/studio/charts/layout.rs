//! Project-free chart review on a trusted parse receipt. Never transfer
//! slots to or from a second segmentation of the same physical page.
use super::{ChartFile, PageReading, ReportBudget, host, read_chart_page, render};
use crate::parse;
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::{Document, Font, PageInput, Role},
    locations,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};
use zeroize::Zeroizing;

#[derive(Deserialize)]
struct Layout {
    pages: Vec<PageInput>,
    fonts: Vec<Font>,
    document: Document,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Stop {
    Position,
    Unsupported,
    Visibility,
    Inspection,
}

impl Stop {
    pub(super) fn explanation(&self) -> &'static str {
        match self {
            Self::Position => "The layout does not establish visible, unambiguous word positions.",
            Self::Unsupported => "This page cannot support native chart inspection.",
            Self::Visibility => "Could not confirm the source frame and visible print.",
            Self::Inspection => "Could not complete the drawing inspection.",
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum ChartPage {
    Inspected(PageReading),
    Unavailable { page: u32, reason: Stop },
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LayoutCharts {
    schema: &'static str,
    pub(super) source_blake3: String,
    pub(super) layout_blake3: String,
    /// True only if inspection ran for every requested page. This does not
    /// certify recognition, the proposed associations or the measured values.
    pub complete: bool,
    /// Ordered like the request. One entry per physical page selected.
    pub(super) pages: Vec<ChartPage>,
}

// Reading excludes material outside the prose flow. Page geometry and
// physical paint determine whether it is eligible for chart review.
#[derive(Default)]
struct Margin {
    outside: Vec<librarian_core::layout::Rect>,
    vertical: Vec<u32>,
}
impl Margin {
    fn inspect(page: &mut PageInput, withheld: &[u32]) -> Option<Self> {
        use librarian_core::layout::Rect;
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

impl LayoutCharts {
    /// A source, layout or engine failure invalidates the whole response.
    /// A missing reading applies to one page and carries no proposed values.
    pub fn inspect(
        library: &Path,
        pdfium: Option<&Path>,
        bytes: &[u8],
        expected: &str,
        source: &Path,
        pages: &[u32],
        series: bool,
    ) -> Result<Self> {
        host::check()?;
        let mut unique = BTreeSet::new();
        ensure!(
            !pages.is_empty() && pages.iter().all(|&p| p > 0 && unique.insert(p)),
            "Select distinct chart pages starting at one"
        );
        ensure!(
            bytes.len() <= librarian_core::records::MAX_BYTES
                && blake3::hash(bytes).to_hex().as_str() == expected,
            "Layout differs from the expected parse receipt or exceeds 128 MiB"
        );
        let mut file = super::super::storage::regular(source)?;
        let stamp = render::file_stamp(&file);
        let len = file.metadata()?.len();
        ensure!(
            len <= 128 << 20,
            "Layout chart review requires a PDF of at most 128 MiB. Use a saved project for a larger file."
        );
        let mut snapshot = Zeroizing::new(Vec::new());
        snapshot
            .try_reserve_exact(len as usize)
            .context("Cannot hold original PDF in memory")?;
        snapshot.resize(len as usize, 0u8);
        for block in snapshot.chunks_mut(65536) {
            host::check()?;
            file.read_exact(block)?;
        }
        ensure!(file.read(&mut [0])? == 0, "PDF changed during inspection");
        let retained = ChartFile { file, stamp };

        // Validate ownership through the same path as locate. Discard the
        // location report before decoding the original typed page evidence.
        let (source_blake3, layout_blake3, blocked, nonflow) = {
            let view = locations::locate_pdf(bytes, expected, snapshot.as_slice(), len, None)
                .map_err(anyhow::Error::msg)?;
            let blocked = view
                .pages
                .iter()
                .filter(|p| !p.stops.is_empty())
                .map(|p| p.number)
                .collect::<BTreeSet<_>>();
            let nonflow = view
                .pages
                .into_iter()
                .filter(|p| unique.contains(&p.number))
                .map(|p| {
                    let ids = p
                        .withheld
                        .into_iter()
                        .filter(|w| {
                            matches!(
                                w.reason,
                                locations::Reason::HiddenElement | locations::Reason::OutsidePage
                            )
                        })
                        .map(|w| w.word)
                        .collect::<Vec<_>>();
                    (p.number, ids)
                })
                .collect::<BTreeMap<_, _>>();
            (view.source_blake3, view.layout_blake3, blocked, nonflow)
        };
        host::check()?;
        let mut input: Layout = serde_json::from_slice(bytes).context(
            "Chart inspection requires the original page and font inventory from parse --words",
        )?;
        let count = input.pages.len();
        ensure!(
            input
                .pages
                .iter()
                .enumerate()
                .all(|(i, p)| p.number as usize == i + 1)
                && pages.iter().all(|&p| p as usize <= count),
            "Chart selection does not match these PDF pages"
        );
        let mut tables = BTreeMap::<_, Vec<_>>::new();
        for element in &input.document.elements {
            if element.role == Role::Table && unique.contains(&element.page) {
                tables.entry(element.page).or_default().push(element);
            }
        }
        let engine = parse::pdfium(library, pdfium)?;
        // Even a selection containing only withheld pages must match the PDF.
        {
            let pdf = engine.load_pdf_from_byte_slice(&snapshot, None)?;
            ensure!(
                usize::try_from(pdf.pages().len())? == count,
                "PDF page count differs from layout"
            );
        }
        let mut result = Self {
            schema: "librarian.layout_charts.v1",
            source_blake3,
            layout_blake3,
            complete: true,
            pages: Vec::new(),
        };
        let mut budget = ReportBudget(4 << 20);
        for &page in pages {
            host::check()?;
            let p = &mut input.pages[page as usize - 1];
            let row = if blocked.contains(&page) {
                ChartPage::Unavailable {
                    page,
                    reason: Stop::Position,
                }
            } else if p.overlays.is_some() && render::sensitive(p) {
                ChartPage::Unavailable {
                    page,
                    reason: Stop::Visibility,
                }
            } else if !parse::chart_scene::eligible(p) {
                ChartPage::Unavailable {
                    page,
                    reason: Stop::Unsupported,
                }
            } else if let Some(margin) =
                Margin::inspect(p, nonflow.get(&page).context("Missing physical page")?)
            {
                // Tick inspection can temporarily mute PDF objects. Never
                // retain the document across pages, including failed attempts.
                let pdf = engine.load_pdf_from_byte_slice(&snapshot, None)?;
                if !matches!(
                    parse::chart_scene::check_layout_page(
                        &pdf,
                        p,
                        &margin.vertical,
                        &mut host::check
                    ),
                    Ok(true)
                ) {
                    ChartPage::Unavailable {
                        page,
                        reason: Stop::Visibility,
                    }
                } else {
                    let pdf = if margin.vertical.is_empty() {
                        pdf
                    } else {
                        drop(pdf);
                        engine.load_pdf_from_byte_slice(&snapshot, None)?
                    };
                    let grids = tables.get(&page).map(Vec::as_slice).unwrap_or_default();
                    match read_chart_page(&pdf, p, &input.fonts, grids, series, host::check) {
                        Ok(reading) if margin.clear(&reading) => ChartPage::Inspected(reading),
                        Ok(_) => ChartPage::Unavailable {
                            page,
                            reason: Stop::Position,
                        },
                        Err(_) => ChartPage::Unavailable {
                            page,
                            reason: Stop::Inspection,
                        },
                    }
                }
            } else {
                ChartPage::Unavailable {
                    page,
                    reason: Stop::Position,
                }
            };
            host::check()?;
            result.complete &= matches!(row, ChartPage::Inspected(_));
            serde_json::to_writer(&mut budget, &row)
                .context("Chart report exceeds 4 MiB. Select fewer pages.")?;
            result.pages.push(row);
        }
        serde_json::to_writer(ReportBudget(4 << 20), &result)
            .context("Chart report exceeds 4 MiB. Select fewer pages.")?;
        retained.finish_file(source, &result.source_blake3, host::check)?;
        Ok(result)
    }
}
