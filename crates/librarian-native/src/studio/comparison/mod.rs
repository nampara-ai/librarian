//! Immutable comparison. Keep values and annotation bodies in the input
//! documents. The report identifies which fields or annotations need review.
mod overlays;
use super::{Project, ProjectError, host};
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::{PageInput, Rect},
    studio::compare::{self, Comparison, Link},
};
use pdfium_render::prelude::*;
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
        img.width() > 0 && img.height() > 0,
        "Empty comparison raster"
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
    ) -> Result<()> {
        let (one, two) = (raster(a)?, raster(b)?);
        self.paired_pages += 1;
        let mut v = Visual {
            left: l.number,
            right: r.number,
            uncertain,
            resized: true,
            left_bbox: frame(l),
            right_bbox: frame(r),
            changed_pixels: None,
            compared_pixels: None,
        };
        if (l.width, l.height) == (r.width, r.height) && one.dimensions() == two.dimensions() {
            if one.as_raw() == two.as_raw() {
                self.exact_raster_matches += 1;
                return Ok(());
            }
            let (w, h) = one.dimensions();
            let mut b = [w, h, 0, 0];
            let mut n = 0u64;
            for ((x, y, p), q) in one.enumerate_pixels().zip(two.pixels()) {
                if p != q {
                    n += 1;
                    b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                }
            }
            v.left_bbox = region(l, b, w, h);
            v.right_bbox = region(r, b, w, h);
            v.changed_pixels = Some(n);
            v.compared_pixels = Some(u64::from(w) * u64::from(h));
            v.resized = false;
        }
        self.differences.push(v);
        Ok(())
    }
}

fn check(
    project: &Project,
    revision: Option<&str>,
    library: &Path,
    sensitive_copy: bool,
) -> Result<()> {
    ensure!(
        revision.is_none_or(|r| r == project.version.revision),
        ProjectError::Stale
    );
    project.with_current(false, || Ok(()))?;
    project.check_readings()?;
    project.check_assets(&project.map.blocks)?;
    project.check_publication_at(Some(library), sensitive_copy, |_| host::check())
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
    host::check()?;
    let (l, r) = (Project::open(left)?, Project::open(right)?);
    check(&l, left_revision, library, sensitive_copy)?;
    check(&r, right_revision, library, sensitive_copy)?;
    let comparison = compare::compare(&l.map, &r.map, l.base_digest() == r.base_digest())
        .context("Invalid comparison page")?;
    let mut appearance = Appearance {
        max_edge_pixels: EDGE as u32,
        paired_pages: 0,
        exact_raster_matches: 0,
        differences: Vec::new(),
    };
    let (mut forms, mut annotations) = (overlays::Survey::default(), overlays::Survey::default());
    let engine = crate::parse::pdfium(library, None)?;
    let (a, b) = (l.pdf(&engine)?, r.pdf(&engine)?);
    ensure!(
        usize::try_from(a.pages().len())? == l.map.input.pages.len()
            && usize::try_from(b.pages().len())? == r.map.input.pages.len(),
        "Unexpected PDF page count"
    );
    for link in &comparison.pages {
        host::check()?;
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
            appearance.inspect(
                x,
                y,
                &l.map.input.pages[(i - 1) as usize],
                &r.map.input.pages[(j - 1) as usize],
                uncertain,
            )?;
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
    l.with_current(false, || {
        r.with_current(false, || {
            l.check_assets(&l.map.blocks)?;
            r.check_assets(&r.map.blocks)?;
            Ok(report)
        })
    })
}
