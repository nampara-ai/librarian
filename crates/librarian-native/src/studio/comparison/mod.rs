//! Immutable comparison. Keep values and annotation bodies in the input
//! documents. The report identifies which fields or annotations need review.
mod overlays;
mod regions;
use super::{Project, ProjectError, host};
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::{PageInput, Rect},
    studio::compare::{self, Comparison, Link},
};
pub use overlays::{Address, Difference, Survey};
use pdfium_render::prelude::*;
pub use regions::Location;
use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;

const EDGE: i32 = 1280;

#[derive(Debug, Serialize, JsonSchema)]
pub enum Format {
    #[serde(rename = "librarian.comparison.v1")]
    V1,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Identity {
    pub source_blake3: String,
    pub base_blake3: String,
    pub revision: String,
    pub journal_events: usize,
    pub pages: usize,
    /// Only PDF widgets were inspected. XFA data, scripts and signatures are not verified.
    pub xfa: bool,
    /// Document attachments reported by PDFium. Their contents were not compared.
    pub unverified_attachments: u16,
}
impl Identity {
    fn new(p: &Project, pdf: &PdfDocument<'_>) -> Self {
        Self {
            source_blake3: p.version.source_blake3.clone(),
            base_blake3: p.base_digest().to_owned(),
            revision: p.version.revision.clone(),
            journal_events: p.version.sequence,
            pages: p.map.input.pages.len(),
            unverified_attachments: pdf.attachments().len(),
            xfa: pdf.form().is_some_and(|f| {
                matches!(
                    f.form_type(),
                    PdfFormType::XfaFull | PdfFormType::XfaForeground
                )
            }),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Report {
    pub schema: Format,
    pub left: Identity,
    pub right: Identity,
    pub sensitive_copy: bool,
    #[serde(flatten)]
    pub comparison: Comparison,
    pub appearance: Appearance,
    pub forms: overlays::Survey,
    pub annotations: overlays::Survey,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Appearance {
    /// Both original PDFs. Manual project edits are reported in changes.
    pub max_edge_pixels: u32,
    pub paired_pages: usize,
    /// Pairs at the same address in byte-identical originals. No pixels compared.
    pub identical_source_pages: usize,
    /// Exact pixel matches among the remaining rendered pairs.
    pub exact_raster_matches: usize,
    pub differences: Vec<Visual>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Visual {
    pub left: u32,
    pub right: u32,
    pub uncertain: bool,
    /// Different page sizes cannot be subtracted on a common pixel grid.
    pub resized: bool,
    pub left_bbox: Rect,
    pub right_bbox: Rect,
    pub changed_pixels: Option<u64>,
    pub compared_pixels: Option<u64>,
    /// None when the original grids cannot be compared.
    pub raster_dimensions: Option<[u32; 2]>,
    /// Disjoint, accounting for every changed pixel in this pair.
    pub locations: Vec<Location>,
    /// Independently indexed intersections with paired source crops.
    /// Includes overprinted text, fields and annotations. These may overlap.
    pub changed_crops: Vec<CropDifference>,
    pub omitted_crops: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CropDifference {
    pub left_block: String,
    pub right_block: String,
    pub uncertain: bool,
    pub source_bbox: Rect,
    pub changed_pixels: u32,
}

fn frame(p: &PageInput) -> Rect {
    Rect::new(0., 0., p.width, p.height)
}

fn region(p: &PageInput, b: [u32; 4], w: u32, h: u32) -> Rect {
    let dx = p.width / w as f32;
    let dy = p.height / h as f32;
    Rect::from_edges(
        b[0] as f32 * dx,
        b[1] as f32 * dy,
        b[2] as f32 * dx,
        b[3] as f32 * dy,
    )
}

fn raster(page: &PdfPage<'_>) -> Result<image::RgbImage> {
    let config = PdfRenderConfig::new()
        .set_target_width(EDGE)
        .set_maximum_height(EDGE)
        .render_form_data(true)
        .render_annotations(true);
    let img = page.render_with_config(&config)?.as_image()?.into_rgb8();
    ensure!(
        (1..=EDGE as u32).contains(&img.width()) && (1..=EDGE as u32).contains(&img.height()),
        "Invalid comparison raster dimensions"
    );
    Ok(img)
}

impl Appearance {
    fn inspect(
        &mut self,
        a: &PdfPage<'_>,
        b: &PdfPage<'_>,
        l: &PageInput,
        r: &PageInput,
        uncertain: bool,
        crops: &[compare::CropPair<'_>],
    ) -> Result<()> {
        let (one, two) = (raster(a)?, raster(b)?);
        let mut v = Visual {
            left: l.number,
            right: r.number,
            uncertain,
            resized: true,
            left_bbox: frame(l),
            right_bbox: frame(r),
            changed_pixels: None,
            compared_pixels: None,
            raster_dimensions: None,
            locations: Vec::new(),
            changed_crops: Vec::new(),
            omitted_crops: 0,
        };
        if (l.width, l.height) == (r.width, r.height) && one.dimensions() == two.dimensions() {
            if one.as_raw() == two.as_raw() {
                self.exact_raster_matches += 1;
                return Ok(());
            }
            let (w, h) = one.dimensions();
            let grid = regions::Grid::new(&one, &two);
            let all = grid
                .page(l)
                .context("Unequal rasters without a changed pixel")?;
            v.left_bbox = all.bbox;
            v.right_bbox = all.bbox;
            v.changed_pixels = Some(u64::from(all.changed_pixels));
            v.raster_dimensions = Some([w, h]);
            v.locations = grid.places(l, all.pixels);
            for pair in crops {
                let n = grid.inside(l, pair.crop);
                if n == 0 {
                    continue;
                }
                if v.changed_crops.len() >= 24 {
                    v.omitted_crops += 1;
                    continue;
                }
                v.changed_crops.push(CropDifference {
                    left_block: pair.left.to_owned(),
                    right_block: pair.right.to_owned(),
                    uncertain: uncertain || pair.uncertain,
                    source_bbox: pair.crop,
                    changed_pixels: n,
                });
            }
            v.compared_pixels = Some(u64::from(w) * u64::from(h));
            v.resized = false;
        }
        self.differences.push(v);
        Ok(())
    }
}

fn check(project: &Project, revision: Option<&str>, sensitive_copy: bool) -> Result<()> {
    ensure!(
        revision.is_none_or(|r| r == project.version.revision),
        ProjectError::Stale
    );
    project.with_current(false, || Ok(()))?;
    project.check_publication_policy(sensitive_copy)?;
    project.check_assets(&project.map.blocks)
}

/// Each side is an independently verified project snapshot. Do not hold
/// a lock while the renderer works. Recheck both identities before release.
pub fn compare_projects(
    library: &Path,
    left: &Path,
    right: &Path,
    left_revision: Option<&str>,
    right_revision: Option<&str>,
    sensitive_copy: bool,
) -> Result<Report> {
    compare_with_progress(
        library,
        left,
        right,
        left_revision,
        right_revision,
        sensitive_copy,
        |_| Ok(()),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    VerifyLeft,
    VerifyRight,
    CheckInk { page: u32 },
    Align,
    Inspect { current: usize, total: usize },
    Recheck,
}

/// The callback may cancel the comparison. Only a complete, revalidated
/// report is returned. Progress never includes document text or field data.
pub fn compare_with_progress(
    library: &Path,
    left: &Path,
    right: &Path,
    left_revision: Option<&str>,
    right_revision: Option<&str>,
    sensitive_copy: bool,
    mut tick: impl FnMut(Step) -> Result<()>,
) -> Result<Report> {
    host::check()?;
    tick(Step::VerifyLeft)?;
    let l = Project::open(left)?;
    check(&l, left_revision, sensitive_copy)?;
    tick(Step::VerifyRight)?;
    let r = Project::open(right)?;
    check(&r, right_revision, sensitive_copy)?;
    l.check_comparison_layers(&r, library, |page| {
        host::check()?;
        tick(Step::CheckInk { page })
    })?;
    tick(Step::Align)?;
    let mut pictures: std::collections::BTreeMap<_, Vec<_>> = std::collections::BTreeMap::new();
    let comparison =
        compare::compare_with_crops(&l.map, &r.map, l.base_digest() == r.base_digest(), |pair| {
            pictures.entry(pair.page).or_default().push(pair);
        })
        .context("Invalid comparison page")?;
    let mut appearance = Appearance {
        max_edge_pixels: EDGE as u32,
        paired_pages: 0,
        identical_source_pages: 0,
        exact_raster_matches: 0,
        differences: Vec::new(),
    };
    let (mut forms, mut annotations) = (overlays::Survey::default(), overlays::Survey::default());
    let engine = crate::parse::pdfium(library, None)?;
    // Each pdf() checks the digest on the same file it opens for PDFium.
    let (a, b) = (l.pdf(&engine)?, r.pdf(&engine)?);
    let same_pdf = l.version.source_blake3 == r.version.source_blake3;
    ensure!(
        usize::try_from(a.pages().len())? == l.map.input.pages.len()
            && usize::try_from(b.pages().len())? == r.map.input.pages.len(),
        "Unexpected PDF page count"
    );
    for (index, link) in comparison.pages.iter().enumerate() {
        host::check()?;
        tick(Step::Inspect {
            current: index + 1,
            total: comparison.pages.len(),
        })?;
        let p = link
            .left
            .map(|i| a.pages().get((i - 1) as PdfPageIndex))
            .transpose()?;
        let q = link
            .right
            .map(|i| b.pages().get((i - 1) as PdfPageIndex))
            .transpose()?;
        let uncertain = matches!(link.basis, Link::Tentative | Link::Unpaired);
        if let (Some(x), Some(y), Some(i), Some(j)) = (&p, &q, link.left, link.right) {
            let one = &l.map.input.pages[(i - 1) as usize];
            let two = &r.map.input.pages[(j - 1) as usize];
            appearance.paired_pages += 1;
            // Extraction can pair different pages of a single original.
            // Skip only the redundant raster work, never the overlay surveys.
            if same_pdf && i == j && (one.width, one.height) == (two.width, two.height) {
                appearance.identical_source_pages += 1;
            } else {
                let crops = pictures.get(&i).map_or(&[][..], Vec::as_slice);
                appearance.inspect(x, y, one, two, uncertain, crops)?;
            }
        }
        let ls = overlays::survey(
            p.as_ref(),
            link.left.map(|i| &l.map.input.pages[(i - 1) as usize]),
        );
        let rs = overlays::survey(
            q.as_ref(),
            link.right.map(|i| &r.map.input.pages[(i - 1) as usize]),
        );
        forms.extend(ls.forms, rs.forms, uncertain);
        annotations.extend(ls.notes, rs.notes, uncertain);
    }
    let report = Report {
        schema: Format::V1,
        left: Identity::new(&l, &a),
        right: Identity::new(&r, &b),
        sensitive_copy,
        comparison,
        appearance,
        forms,
        annotations,
    };
    host::check()?;
    tick(Step::Recheck)?;
    l.with_current(false, || {
        r.with_current(false, || {
            l.check_assets(&l.map.blocks)?;
            r.check_assets(&r.map.blocks)?;
            Ok(report)
        })
    })
}
