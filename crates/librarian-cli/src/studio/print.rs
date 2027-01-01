//! A private, read-only view of the printed evidence for one OCR disagreement.
//! Never use a comparison to add a vote or change a review decision.
use anyhow::{Context, Result, ensure};
use base64::Engine as _;
use librarian_core::{
    layout::{Exclusion, Origin, PageInput, Rect, Word},
    studio::clean::{Question, SourceKind},
};
use librarian_native::studio::{Project, ProjectError, ReviewSheet};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fmt::Write,
    io::Cursor,
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub struct ComparePrint {
    project: PathBuf,
    /// One-based question from studio plan.
    #[arg(long)]
    question: usize,
    #[arg(long)]
    plan_id: String,
    #[arg(long)]
    mark_revision: String,
    /// Reopen the edition used for the question list, if any.
    #[arg(long)]
    edition: Option<PathBuf>,
    /// New private .html file outside the project. Contains original PDF pixels.
    #[arg(short, long)]
    output: PathBuf,
}

#[derive(Serialize)]
struct Spot {
    slot: u32,
    bbox: Rect,
}

#[derive(Serialize)]
struct Comparison {
    page: u32,
    question: usize,
    source_blake3: String,
    revision: String,
    plan_id: String,
    mark_revision: String,
    original: Spot,
    optical: Spot,
    digit_examples: Vec<Spot>,
    letter_examples: Vec<Spot>,
}

pub(super) fn eligible(q: &Question) -> bool {
    if q.source != SourceKind::AlternativeOcr
        || q.words.len() != 1
        || q.other_words.len() != 1
        || q.current.len() != q.alternative.len()
        || q.current.len() > 64
    {
        return false;
    }
    // Require just one ASCII substitution. Do not project ligatures, whitespace
    // changes or a shifted punctuation mark to a single physical character.
    let mut changed = false;
    for (x, y) in q.current.bytes().zip(q.alternative.bytes()) {
        if x == y {
            if !x.is_ascii_digit() && !matches!(x, b'-' | b'.' | b',') {
                return false;
            }
        } else if !changed && matches!((x, y), (b'1', b'l') | (b'l', b'1')) {
            changed = true;
        } else {
            return false;
        }
    }
    changed
}

fn upright(w: &Word, p: &PageInput) -> bool {
    let b = w.bbox;
    !w.rotated
        && w.quarter_turns == 0
        && !w.leftward
        && b.w > 0.
        && b.h > 0.
        && b.x > 2.
        && b.y > 2.
        && b.right() < p.width - 2.
        && b.bottom() < p.height - 2.
}

fn digits(s: &str) -> String {
    s.bytes()
        .filter_map(|c| match c {
            b'0'..=b'9' => Some(c as char),
            b'l' => Some('1'),
            _ => None,
        })
        .collect()
}

struct Candidate<'a> {
    word: &'a str,
    height: f32,
    distance: f32,
    spot: Spot,
}

fn examples(mut v: Vec<Candidate<'_>>) -> Vec<Spot> {
    v.sort_unstable_by(|a, b| {
        a.height
            .total_cmp(&b.height)
            .then(a.distance.total_cmp(&b.distance))
            .then(a.spot.slot.cmp(&b.spot.slot))
    });
    let mut previous = BTreeSet::new();
    v.into_iter()
        .filter(|e| previous.insert(e.word))
        .take(2)
        .map(|e| e.spot)
        .collect()
}

fn locate(project: &Project, sheet: &ReviewSheet, question: usize) -> Result<Comparison> {
    let i = question.checked_sub(1).context("Questions start at one")?;
    let q = sheet
        .questions
        .get(i)
        .context("Question outside this plan")?;
    ensure!(
        eligible(q),
        "Choose a single OCR disagreement between digit one and lowercase L"
    );
    ensure!(
        matches!(sheet.marks.get(i), Some(None)),
        "Choose an unmarked question"
    );
    let p = project
        .map
        .input
        .pages
        .get(q.page.checked_sub(1).context("Missing page")? as usize)
        .filter(|p| p.number == q.page)
        .context("Missing page")?;
    ensure!(
        !project.sensitive_pages().contains(&p.number)
            && p.overlays
                .as_ref()
                .is_some_and(|s| s.complete && s.items.is_empty())
            && p.bad_chars == 0
            && p.pdf_to_view == Some([1., 0., 0., -1., 0., p.height]),
        "This page needs direct inspection in the PDF"
    );
    let word = |n: u32| {
        p.words
            .get(n as usize)
            .context("Missing word on saved page")
    };
    let (slot, other) = (q.words[0], q.other_words[0]);
    let (target, alt) = (word(slot)?, word(other)?);
    let a = target.bbox;
    let b = alt.bbox;
    ensure!(
        target.text == q.current
            && alt.text == q.alternative
            && upright(target, p)
            && upright(alt, p)
            && target.origin == Origin::OcrLayer
            && target.hidden
            && target.excluded.is_none()
            && alt.origin == Origin::Ocr
            && !alt.hidden
            && alt.excluded == Some(Exclusion::OcrConflict(slot))
            && a.intersection_area(&b) >= 0.75 * (a.w * a.h).min(b.w * b.h),
        "No matching pair of original word rectangles. Inspect the page directly"
    );
    let mut active = BTreeSet::new();
    let mut owned = false;
    for block in project
        .map
        .blocks
        .iter()
        .filter(|b| b.visible() && !b.edited && b.element.page == p.number)
    {
        let e = &block.element;
        if e.id == q.block && e.words.contains(&slot) {
            owned = true;
        }
        active.extend(e.words.iter().copied());
    }
    ensure!(
        owned,
        "The original word is no longer in this visible block"
    );
    // Withhold competing questions, their complete line bands and their
    // number strings. Use the page's text layer to FIND crops, never as truth.
    let mut lines = BTreeSet::new();
    let mut bands = Vec::new();
    let mut omit = BTreeSet::new();
    for row in &sheet.questions {
        if eligible(row) {
            for text in [&row.current, &row.alternative] {
                omit.insert(digits(text));
                omit.extend(
                    text.split(|c: char| !c.is_ascii_digit())
                        .filter(|s| s.len() >= 2)
                        .map(str::to_owned),
                );
            }
        }
        if row.page == p.number {
            for &idx in row.words.iter().chain(&row.other_words) {
                let w = word(idx)?;
                lines.insert(w.line);
                bands.push((w.bbox.y - 1., w.bbox.bottom() + 1.));
            }
        }
    }
    for w in &p.words {
        if let Some(Exclusion::OcrConflict(idx)) = w.excluded {
            active.remove(&idx);
        }
    }
    // Prefix maxima let each candidate test all prior bands with one lookup.
    bands.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = 0f32;
    for (_, bottom) in &mut bands {
        end = end.max(*bottom);
        *bottom = end;
    }
    let (mut digit, mut letter) = (Vec::new(), Vec::new());
    for idx in active {
        let w = word(idx)?;
        let r = w.bbox;
        let ratio = r.h / a.h;
        // An original hidden word can retain Native provenance when no
        // reread was requested there. It can locate a crop in a live block.
        // Neither provenance proves what the pixels say. This does not relax
        // the requirement for two rival readings at the disputed word.
        if w.excluded.is_some()
            || !matches!(w.origin, Origin::Native | Origin::OcrLayer)
            || !w.hidden
            || !upright(w, p)
            || w.font != target.font
            || w.size * 0.67 > target.size
            || target.size * 0.67 > w.size
            || !(0.70..=1.30).contains(&ratio)
            || lines.contains(&w.line)
        {
            continue;
        }
        let n = bands.partition_point(|&(top, _)| top < r.bottom());
        if n > 0 && bands[n - 1].1 > r.y {
            continue;
        }
        let s = w.text.trim_matches([',', '.']);
        let bucket = if (2..=3).contains(&s.len())
            && s.bytes().all(|c| c.is_ascii_digit())
            && s.matches('1').count() == 1
            && !omit.contains(s)
        {
            &mut digit
        } else if (3..=10).contains(&s.len())
            && s.bytes().all(|c| c.is_ascii_lowercase())
            && s.matches('l').count() == 1
        {
            &mut letter
        } else {
            continue;
        };
        bucket.push(Candidate {
            word: s,
            height: (ratio - 1.).abs(),
            distance: (r.y - a.y).abs(),
            spot: Spot { slot: idx, bbox: r },
        });
    }
    ensure!(
        !digit.is_empty() && !letter.is_empty(),
        "No suitable examples for both shapes on this page. Inspect the original"
    );
    Ok(Comparison {
        page: p.number,
        question,
        source_blake3: sheet.source_blake3.clone(),
        revision: sheet.revision.clone(),
        plan_id: sheet.plan_id.clone(),
        mark_revision: sheet.mark_revision.clone(),
        original: Spot { slot, bbox: a },
        optical: Spot {
            slot: other,
            bbox: b,
        },
        digit_examples: examples(digit),
        letter_examples: examples(letter),
    })
}

// Never echo the text layer, arbitrary filenames or OCR strings into the page.
// The only insertions are integers, validated digests and freshly encoded pixels.
struct Frame {
    image: image::DynamicImage,
    x: f32,
    y: f32,
}

#[derive(Serialize)]
struct Crop {
    slot: u32,
    width: u32,
    height: u32,
    left: u32,
    length: u32,
    top: u32,
    rows: u32,
    png: String,
}

#[derive(Serialize)]
struct Excerpts {
    word: Crop,
    line: Crop,
    digits: Vec<Crop>,
    letters: Vec<Crop>,
}

impl Crop {
    fn append(&self, html: &mut String, context: bool) -> Result<()> {
        let class = if context { "context" } else { "sample" };
        let slot = self.slot;
        write!(
            html,
            r#"<figure class="{class}" style="--w:{};--left:{};--length:{};--h:{};--top:{};--rows:{}"><div class="strip"><div class="ink"><img width="{}" height="{}" src="data:image/png;base64,{}" alt="Original print at source slot {slot}"><div class="line"></div><div class="sides"></div></div></div><figcaption>Source slot {slot}</figcaption></figure>"#,
            self.width,
            self.left,
            self.length,
            self.height,
            self.top,
            self.rows,
            self.width,
            self.height,
            self.png
        )?;
        Ok(())
    }
}
impl Frame {
    fn crop(&self, r: Rect, margin: f32, slot: u32) -> Result<Crop> {
        let x0 = ((r.x - r.h * margin) * self.x).floor().max(0.) as u32;
        let x1 = (((r.right() + r.h * margin) * self.x).ceil() as u32).min(self.image.width());
        let y0 = ((r.y - r.h * 0.6) * self.y).floor().max(0.) as u32;
        let y1 = (((r.bottom() + r.h * 0.6) * self.y).ceil() as u32).min(self.image.height());
        let (left, right) = (
            (r.x * self.x).floor() as u32,
            (r.right() * self.x).ceil() as u32,
        );
        // Margins can contain letters from an adjacent line. Keep the
        // true word interval along both dimensions of the original crop.
        let top = (r.y * self.y).floor() as u32;
        let bottom = (r.bottom() * self.y).ceil() as u32;
        ensure!(
            x0 <= left
                && left < right
                && right <= x1
                && y0 <= top
                && top < bottom
                && bottom <= y1
                && r.h * self.y >= 12.,
            "No distinct printed interval at this scale"
        );
        let (w, h) = (x1 - x0, y1 - y0);
        ensure!(
            w <= 1600 && h <= 360,
            "Word crop exceeds the comparison limit"
        );
        let mut data = Cursor::new(Vec::new());
        self.image
            .crop_imm(x0, y0, w, h)
            .write_to(&mut data, image::ImageFormat::Png)?;
        let png = base64::engine::general_purpose::STANDARD.encode(data.into_inner());

        Ok(Crop {
            slot,
            width: w,
            height: h,
            left: left - x0,
            length: right - left,
            top: top - y0,
            rows: bottom - top,
            png,
        })
    }
}

impl Comparison {
    fn excerpts(&self, p: &Project, library: &Path) -> Result<Excerpts> {
        let page = &p.map.input.pages[self.page as usize - 1];
        let scale = (4096. / page.width.max(page.height)).min(5.25);
        let width = (page.width * scale).round() as u32;
        ensure!(
            width >= 100 && page.height * scale > 0. && page.height * scale <= 4097.,
            "This page cannot be shown at a common scale"
        );
        let preview = p.preview_with_info(library, self.page, width, None)?;
        let image = image::load_from_memory_with_format(&preview.png, image::ImageFormat::Png)?;
        let x = image.width() as f32 / page.width;
        let y = image.height() as f32 / page.height;
        ensure!(
            image.width() == preview.info.frame_width_px
                && image.height() == preview.info.frame_height_px
                && (x - y).abs() < x * 0.02,
            "Unexpected page frame"
        );

        let frame = Frame { image, x, y };
        let target = self.original.bbox.union(&self.optical.bbox);
        let gather = |spots: &[Spot]| -> Result<Vec<Crop>> {
            spots
                .iter()
                .map(|s| frame.crop(s.bbox, 0.8, s.slot))
                .collect()
        };
        Ok(Excerpts {
            word: frame.crop(target, 0.8, self.original.slot)?,
            line: frame.crop(target, 9., self.original.slot)?,
            digits: gather(&self.digit_examples)?,
            letters: gather(&self.letter_examples)?,
        })
    }

    fn render(&self, p: &Project, library: &Path) -> Result<String> {
        let mut html = String::from(include_str!("print.html"));
        for hash in [
            &self.source_blake3,
            &self.revision,
            &self.plan_id,
            &self.mark_revision,
        ] {
            ensure!(
                hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
                "Unexpected review identity"
            );
        }
        let images = self.excerpts(p, library)?;
        let widest = std::iter::once(&images.word)
            .chain(&images.digits)
            .chain(&images.letters)
            .map(|c| c.width)
            .max()
            .context("Missing comparison word")?;
        write!(
            html,
            r#"<h1>Digit one or lowercase L?</h1>
<p>Page {} · Question {} · Document <strong>{}</strong> · Revision <strong>{}</strong></p>
</header>
<p class="guide">Compare the character with other print on this page. The marks in the margins follow the OCR word positions and can be off.</p>
<div class="board" style="--widest:{widest}"><section><h2>Disputed word</h2><div class="samples">"#,
            self.page,
            self.question,
            &self.source_blake3[..12],
            &self.revision[..12]
        )?;
        images.word.append(&mut html, false)?;
        html.push_str(r#"</div></section><section class="line-view"><h2>Surrounding line</h2><div class="samples">"#);
        images.line.append(&mut html, true)?;
        html.push_str("</div></section>");
        for (key, items) in [
            ("Possible digit 1", &images.digits),
            ("Possible lowercase L", &images.letters),
        ] {
            write!(html, r#"<section><h2>{key}</h2><div class="samples">"#)?;
            for crop in items {
                crop.append(&mut html, false)?;
            }
            html.push_str("</div></section>");
        }
        html.push_str("</div>");
        write!(
            html,
            r#"<footer><p>The disputed word and examples share one scale. The surrounding line is shown separately to fit. The type weight may differ, and the OCR that found these examples can be wrong. If the shapes look alike, leave the question open.</p>
<p><b>Read-only snapshot.</b> Saving this file leaves the project and review marks unchanged. Keep the visible page excerpts private.</p>
<details><summary>Snapshot details</summary><p>Source BLAKE3<code>{}</code></p><p>Project revision<code>{}</code></p><p>Question list<code>{}</code></p><p>Review marks<code>{}</code></p><p>Alternative source slot {}</p></details></footer></main></body></html>"#,
            self.source_blake3, self.revision, self.plan_id, self.mark_revision, self.optical.slot
        )?;
        Ok(html)
    }
}

// Same source and review checks as the saved comparison. The editor receives
// individual PNGs only. No path, HTML, word string or mark command is accepted.
pub(super) fn in_session(
    p: &Project,
    library: &Path,
    edition: Option<&Path>,
    plan_id: &str,
    marks: &str,
    question: usize,
    confirm_only: bool,
) -> Result<serde_json::Value> {
    let sheet = p.inspection_sheet(edition, plan_id, marks)?;
    let comparison = locate(p, &sheet, question)?;
    drop(sheet);
    if confirm_only {
        // Revalidate a decoded sample without returning pixels or rendering
        // a second page. The plan and any attached edition were checked above.
        p.confirm_review_state(marks)?;
        return Ok(serde_json::json!({
            "version":p.version, "page":comparison.page, "question":question,
            "source_blake3":comparison.source_blake3, "revision":comparison.revision,
            "plan_id":comparison.plan_id, "mark_revision":comparison.mark_revision,
            "slot":comparison.original.slot, "confirmed":true
        }));
    }
    let reply = comparison.excerpts(p, library)?;
    // Re-open after drawing, with the session's original directory binding.
    let fresh = p.refresh()?;
    ensure!(
        fresh.version.revision == comparison.revision
            && fresh.version.source_blake3 == comparison.source_blake3,
        ProjectError::Stale
    );
    let confirmed = fresh.inspection_sheet(edition, plan_id, marks)?;
    ensure!(
        confirmed.source_blake3 == comparison.source_blake3
            && confirmed.revision == comparison.revision,
        ProjectError::Stale
    );
    fresh.confirm_review_state(marks)?;
    Ok(serde_json::json!({
      "version":p.version, "page":comparison.page, "question":question,
      "source_blake3":comparison.source_blake3, "revision":comparison.revision,
      "plan_id":comparison.plan_id, "mark_revision":comparison.mark_revision,
      "line":reply.line,"word":reply.word,"digits":reply.digits,"letters":reply.letters
    }))
}

impl ComparePrint {
    fn save(&self, library: &Path, opened: Option<&Project>) -> Result<(Comparison, PathBuf)> {
        let filename = self
            .output
            .file_name()
            .and_then(|s| s.to_str())
            .context("Expected a UTF-8 filename")?;
        ensure!(
            self.output.to_str().is_some_and(|s| s.ends_with(filename))
                && self
                    .output
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("html")),
            "Use a new .html file"
        );
        let dir = self
            .output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()?;
        ensure!(
            !dir.starts_with(self.project.canonicalize()?),
            "Choose a location outside the project"
        );
        librarian_native::studio::check_output_folder(&dir)?;
        let out = dir.join(filename);
        // The terminal's path prompt can outlive the opened directory.
        // Bind both sides of the render to that same project where the
        // platform supports physical location checks.
        let p = match opened {
            Some(original) => original.refresh()?,
            None => Project::open(&self.project)?,
        };
        let sheet = p.review(self.edition.as_deref())?;
        ensure!(sheet.plan_id == self.plan_id, ProjectError::Stale);
        ensure!(
            sheet.mark_revision == self.mark_revision,
            ProjectError::MarksChanged
        );
        let comparison = locate(&p, &sheet, self.question)?;
        let html = comparison.render(&p, library)?;
        drop(sheet);
        // A mark or journal change while drawing must not silently relabel the picture.
        let refreshed = p.refresh()?;
        drop(p);
        let fresh = refreshed.review(self.edition.as_deref())?;
        ensure!(
            fresh.source_blake3 == comparison.source_blake3
                && fresh.revision == comparison.revision
                && fresh.plan_id == self.plan_id,
            ProjectError::Stale
        );
        ensure!(
            fresh.mark_revision == self.mark_revision,
            ProjectError::MarksChanged
        );
        librarian_native::write_new_file(&out, html.as_bytes())?;
        Ok((comparison, out))
    }

    pub(super) fn run(&self, library: &Path) -> Result<()> {
        let (comparison, output) = self.save(library, None)?;
        super::emit(&serde_json::json!({"output":output,"comparison":comparison}))
    }
}

pub(super) fn save_question(
    terminal: &mut ratatui::DefaultTerminal,
    project: &Project,
    library: &Path,
    sheet: &ReviewSheet,
    question: usize,
    edition: Option<&Path>,
) -> Result<()> {
    let Some(name) = crate::ui::input(
        terminal,
        &format!(
            "Compare print · Page {} · Question {}",
            sheet.questions[question - 1].page,
            question
        ),
        "Enter an unused .html path in a private folder. This saves original page excerpts. Esc cancels.",
        "",
        false,
    )?
    else {
        return Ok(());
    };
    let command = ComparePrint {
        project: project.path().to_owned(),
        question,
        plan_id: sheet.plan_id.clone(),
        mark_revision: sheet.mark_revision.clone(),
        edition: edition.map(Path::to_owned),
        output: PathBuf::from(name.as_str()),
    };
    let (_, path) = command.save(library, Some(project))?;
    crate::ui::notice(
        terminal,
        "Comparison saved · no marks changed",
        &crate::ui::clean(&path.to_string_lossy()),
    )
}
