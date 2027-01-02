//! Read-only widget inventory. Stored field data is never proof of what was printed.
mod captions;

use super::{Project, ProjectError, host, render};
use crate::parse;
use anyhow::{Result, bail, ensure};
use librarian_core::layout::{self, Origin, OverlayKind as Kind, PageInput, Rect};
use librarian_core::studio::OverlayCounts;
use pdfium_render::prelude::*;
use serde::Serialize;

const MAX_PAGES: u32 = 4096;
const MAX_TEXT_BYTES: usize = 4096;

#[derive(Serialize, schemars::JsonSchema)]
#[schemars(rename = "FormReport")]
pub struct Report<P, V> {
    schema: V,
    source_blake3: String,
    base_blake3: String,
    revision: String,
    page_count: u32,
    requested_page: Option<u32>,
    include_values: bool,
    verification: &'static str,
    reported_widgets: usize,
    pages: Vec<FormPage<P>>,
}

/// The original form report and its closed placement vocabulary.
pub type FormReport = Report<captions::LegacyPlacement, &'static str>;

/// Includes unambiguous captions centered below a rule.
pub type FormReportV2 = Report<captions::Placement, Version2>;

#[derive(Serialize, schemars::JsonSchema)]
pub enum Version2 {
    #[serde(rename = "librarian.forms.v2")]
    Extended,
}

#[derive(Serialize, schemars::JsonSchema)]
#[schemars(rename = "FormPage")]
struct FormPage<P> {
    page: u32,
    width: f32,
    height: f32,
    status: &'static str,
    stored_coverage: Option<OverlayCounts>,
    annotation_slots: Option<usize>,
    source_coverage: Option<OverlayCounts>,
    omitted_widgets: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    caption_status: Option<&'static str>,
    widgets: Vec<Widget<P>>,
}

#[derive(Serialize, schemars::JsonSchema)]
#[schemars(rename = "Widget")]
struct Widget<P> {
    index: u32,
    kind: Kind,
    bbox: Option<Rect>,
    hidden: bool,
    disposition: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<Stored>,
    #[serde(skip_serializing_if = "Option::is_none")]
    caption_hint: Option<captions::Hint<P>>,
}

#[derive(Serialize, schemars::JsonSchema)]
#[serde(untagged)]
enum Stored {
    Text(String),
    Button { widget_state: &'static str },
}

struct Inspection {
    include_values: bool,
    captions: bool,
    slots: usize,
    widgets: usize,
    bytes: usize,
}

// /AS belongs to this widget. /V may be shared by an entire radio group.
// Never emit export names or infer an unchecked widget from a missing /AS.
fn state(name: Option<String>) -> Option<&'static str> {
    let name = name?;
    let name = name.strip_prefix('/').unwrap_or(&name);
    let invalid = |c: char| c.is_control() || c == '\u{fffd}';
    if name.len() > 256 || name.trim().is_empty() || name.contains(invalid) {
        return None;
    }
    Some(if name == "Off" { "off" } else { "non_off" })
}

fn read(a: &PdfPageAnnotation<'_>, bytes: &mut usize) -> Result<Stored, &'static str> {
    let field = a.as_form_field().ok_or("unavailable")?;
    if !field.is_exported_on_submit() {
        return Err("no_export");
    }
    if let Some(c) = field.as_checkbox_field() {
        return Ok(Stored::Button {
            widget_state: state(c.appearance_stream()).ok_or("unknown_state")?,
        });
    }
    if let Some(r) = field.as_radio_button_field() {
        return Ok(Stored::Button {
            widget_state: state(r.appearance_stream()).ok_or("unknown_state")?,
        });
    }
    if *bytes == 0 {
        return Err("text_limit");
    }
    let text = if let Some(t) = field.as_text_field() {
        if t.is_password() {
            return Err("password");
        }
        t.value()
    } else if let Some(c) = field.as_combo_box_field() {
        c.value()
    } else if let Some(l) = field.as_list_box_field() {
        l.value()
    } else {
        return Err("unsupported");
    };
    let text = text.ok_or("unavailable")?;
    if text.len() > MAX_TEXT_BYTES.min(*bytes) {
        return Err("text_limit");
    }
    let invalid = |c: char| c == '\u{fffd}' || c.is_control() && !"\n\r\t".contains(c);
    if text.trim().is_empty() {
        return Err("empty");
    }
    if text.contains(invalid) {
        return Err("unreadable");
    }
    *bytes -= text.len();
    Ok(Stored::Text(text))
}

// All rectangles must fit inside the original page, before clipping.
fn on_page(sheet: Option<PdfRect>, a: &PdfPageAnnotation<'_>) -> bool {
    let (Some(b), Ok(r)) = (sheet, a.bounds()) else {
        return false;
    };
    let (x0, y0, x1, y1) = (
        r.left().value,
        r.bottom().value,
        r.right().value,
        r.top().value,
    );
    [x0, y0, x1, y1].into_iter().all(f32::is_finite)
        && x0 != x1
        && y0 != y1
        && x0.min(x1) >= b.left().value
        && y0.min(y1) >= b.bottom().value
        && x0.max(x1) <= b.right().value
        && y0.max(y1) <= b.top().value
}

fn inspect<P: captions::Contract>(
    pdf: &PdfDocument<'_>,
    p: &PageInput,
    scan: &mut Inspection,
) -> Result<FormPage<P>> {
    use PdfFormType as T;
    let mut out = FormPage {
        page: p.number,
        width: p.width,
        height: p.height,
        status: "page_unavailable",
        caption_status: scan.captions.then_some("unavailable"),
        stored_coverage: p.overlays.as_ref().map(OverlayCounts::from),
        source_coverage: None,
        annotation_slots: None,
        omitted_widgets: 0,
        widgets: Vec::new(),
    };
    let Ok(page) = pdf.pages().get((p.number - 1).try_into()?) else {
        return Ok(out);
    };
    let annotations = page.annotations();
    let count = annotations.len();
    out.annotation_slots = Some(count);
    let work = count.min(layout::MAX_ANNOTATION_SLOTS);
    if work > scan.slots {
        out.status = "document_limit";
        return Ok(out);
    }
    scan.slots -= work;
    // Resurvey with the importer's own clipping and transform. The saved
    // map alone cannot establish eligibility for private field inspection.
    let (current, same_frame) = parse::original_overlays(&page, p, parse::OverlayScope::All);
    out.source_coverage = Some(OverlayCounts::from(&current));
    let sheet = page.boundaries().bounding().ok().map(|b| b.bounds);
    let form = pdf.form().map(|f| f.form_type());
    let mut xfa = matches!(form, Some(T::XfaFull | T::XfaForeground));
    let mut missing = false;
    let mut pending = Vec::new();
    for item in current.items.iter().filter(|o| o.kind.is_field()) {
        if scan.widgets == 0 {
            out.omitted_widgets += 1;
            continue;
        }
        scan.widgets -= 1;
        let annotation = annotations.get(item.index as usize).ok();
        missing |= annotation.is_none();
        xfa |= annotation
            .as_ref()
            .is_some_and(|a| a.annotation_type() == PdfPageAnnotationType::XfaWidget);
        pending.push((item, annotation));
    }
    let mut covers = Vec::new();
    let mut uncertain = || {
        let Ok(painted) = parse::overpaint_candidates(&page, p, |_, _| true, &mut host::check)
        else {
            return true;
        };
        // A control can have no underlying native words. Check the entire
        // widget as well as the text underneath any late paint.
        if painted.len().saturating_mul(pending.len()) > 4_000_000 {
            return true;
        }
        covers = painted;
        page.rotation().is_err()
            || sheet.is_none()
            || p.words
                .iter()
                .any(|w| w.lacks_visible_support() || w.hidden || w.origin == Origin::OcrLayer)
    };
    let unavailable = match &p.overlays {
        _ if count > work || out.omitted_widgets > 0 => Some("limit_reached"),
        _ if missing => Some("annotation_unreadable"),
        _ if xfa => Some("xfa"),
        _ if current.items.iter().any(|i| i.kind == Kind::Redaction) => Some("redaction"),
        None => Some("missing_survey"),
        Some(s) if !s.complete || !current.complete => Some("incomplete_survey"),
        Some(s) if !same_frame || p.unopened || *s != current => Some("source_mismatch"),
        _ if render::sensitive(p) => Some("redaction_or_covered_words"),
        _ if pending.is_empty() => None,
        _ if form != Some(T::Acrobat) => Some("form_unavailable"),
        _ => None,
    };
    // The request for private values must not change the reason a caption
    // was skipped. Both reports may use the same page visibility survey.
    let caption_target = scan.captions
        && !p.words.is_empty()
        && pending
            .iter()
            .any(|(item, _)| matches!(item.kind, Kind::TextField | Kind::Choice));
    let visibility_uncertain = unavailable.is_none()
        && !pending.is_empty()
        && (scan.include_values || caption_target)
        && uncertain();
    let hold = if scan.include_values && visibility_uncertain {
        Some("visibility_uncertain")
    } else {
        unavailable
    };
    out.status = hold.unwrap_or("complete");
    out.caption_status = if scan.captions {
        match unavailable {
            Some(reason) => Some(reason),
            _ if pending.is_empty() => Some("no_fields"),
            _ if !caption_target => Some("no_candidates"),
            _ if visibility_uncertain => Some("visibility_uncertain"),
            _ => captions::preflight(p, pending.len(), covers.len()),
        }
    } else {
        None
    };
    let inspect_captions = scan.captions && out.caption_status.is_none();
    host::check()?;
    let mut eligible = Vec::new();
    for (item, annotation) in pending {
        let overlaps = |r: Rect| {
            covers.iter().any(|b| b.intersection_area(&r) > 0.)
                || current.items.iter().any(|o| {
                    o.index != item.index
                        && !o.hidden
                        && o.bbox.is_some_and(|b| b.intersection_area(&r) > 0.)
                })
        };
        let candidate = match (hold, item.bbox, annotation.as_ref()) {
            (_, _, None) => Err("annotation_unreadable"),
            _ if item.hidden => Err("hidden"),
            (_, _, Some(a)) if a.is_invisible_if_unsupported() => Err("visibility_uncertain"),
            _ if matches!(item.kind, Kind::Widget | Kind::Signature) => Err("unsupported"),
            (_, None, _) => Err("unlocated"),
            (_, _, Some(a)) if !on_page(sheet, a) => Err("off_page_or_unlocated"),
            (Some(reason), _, _) => Err(reason),
            (_, Some(r), Some(a)) => Ok((r, a)),
        };
        let text_control = inspect_captions && matches!(item.kind, Kind::TextField | Kind::Choice);
        let blocked =
            (scan.include_values || text_control) && candidate.is_ok_and(|(r, _)| overlaps(r));
        if text_control
            && !blocked
            && let Ok((_, a)) = candidate
            && let Some(field) = a.as_form_field()
            && field.is_exported_on_submit()
            && field.as_text_field().is_none_or(|t| !t.is_password())
        {
            eligible.push(out.widgets.len());
        }
        let result = candidate.and_then(|(_, a)| {
            if !scan.include_values {
                Err("metadata_only")
            } else if blocked {
                Err("visibility_uncertain")
            } else {
                read(a, &mut scan.bytes)
            }
        });
        let (disposition, value) = match result {
            Ok(v) => ("stored_unverified", Some(v)),
            Err(reason) => (reason, None),
        };
        out.widgets.push(Widget {
            index: item.index,
            kind: item.kind,
            bbox: item.bbox,
            hidden: item.hidden,
            disposition,
            value,
            caption_hint: None,
        });
    }
    if inspect_captions {
        out.caption_status = Some(captions::link(p, &covers, &eligible, &mut out.widgets));
    }
    Ok(out)
}

impl Project {
    /// Reopen the verified source without flattening any form or saving an edit.
    /// Stored values, when requested, are private and have no appearance guarantee.
    pub fn inspect_forms(
        &self,
        library: &std::path::Path,
        page: Option<u32>,
        include_values: bool,
    ) -> Result<FormReport> {
        self.form_report(library, page, include_values, false)
    }

    /// Link printed source words to original controls on one page.
    pub fn inspect_form_captions(
        &self,
        library: &std::path::Path,
        page: u32,
        include_values: bool,
    ) -> Result<FormReport> {
        self.form_report(library, Some(page), include_values, true)
    }

    /// Use the extended placement vocabulary on request. Caption links
    /// and stored values remain separate, single-page options.
    pub fn inspect_forms_v2(
        &self,
        library: &std::path::Path,
        page: Option<u32>,
        include_values: bool,
        captions: bool,
    ) -> Result<FormReportV2> {
        self.form_report(library, page, include_values, captions)
    }

    fn form_report<P: captions::Contract>(
        &self,
        library: &std::path::Path,
        page: Option<u32>,
        include_values: bool,
        captions: bool,
    ) -> Result<Report<P, P::Version>> {
        host::check()?;
        let input = &self.map.input.pages;
        let total = u32::try_from(input.len())?;
        let range = match page {
            Some(n) if (1..=total).contains(&n) => n..=n,
            Some(_) => bail!("Page outside this PDF"),
            None if include_values => bail!("Choose one page to inspect stored values"),
            None if captions => bail!("Choose one page for caption hints"),
            None if total > MAX_PAGES => bail!("Choose one page for a large PDF"),
            None => 1..=total,
        };
        self.with_current(false, host::check)?;
        let engine = parse::pdfium(library, None)?;
        let pdf = self.pdf(&engine)?;
        ensure!(
            self.map.source.blake3 == self.version.source_blake3
                && usize::try_from(pdf.pages().len())? == input.len(),
            ProjectError::Stale
        );
        let mut scan = Inspection {
            include_values,
            captions,
            slots: 8 * layout::MAX_ANNOTATION_SLOTS,
            widgets: 8 * layout::MAX_OVERLAY_ITEMS,
            bytes: 64 * 1024,
        };
        let mut pages = Vec::new();
        for n in range {
            host::check()?;
            let i = (n - 1) as usize;
            let p = &input[i];
            ensure!(
                p.number == n && self.map.coverage.get(i).is_some_and(|c| c.page == n),
                ProjectError::Stale
            );
            pages.push(inspect(&pdf, p, &mut scan)?);
        }
        self.with_current(false, host::check)?;
        Ok(Report {
            schema: P::SCHEMA,
            source_blake3: self.version.source_blake3.clone(),
            base_blake3: self.base_digest().to_owned(),
            revision: self.version.revision.clone(),
            page_count: total,
            requested_page: page,
            include_values,
            verification: "unverified",
            reported_widgets: pages.iter().map(|p| p.widgets.len()).sum(),
            pages,
        })
    }
}
