use super::{desk, open_bound};
use crate::ui;
use anyhow::{Result, ensure};
use librarian_native::studio::{Engine, NumberAgreement as Agreement, NumberCheck, Project};
use ratatui::DefaultTerminal;
use std::{path::Path, sync::atomic::Ordering};

fn shown(s: &str) -> String {
    // Never print a control or direction override, or quietly drop its
    // position from the middle of an apparent amount.
    let mut chars = s.chars();
    let mut out = chars
        .by_ref()
        .take(64)
        .flat_map(char::escape_debug)
        .collect::<String>();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn status(a: Agreement) -> &'static str {
    match a {
        Agreement::MatchesOcr => "Both match OCR",
        Agreement::MatchesNative => "Both match PDF text",
        Agreement::Different => "Both differ from saved text",
        Agreement::Disagreement => "Readings differ",
        Agreement::Inconclusive => "Check print",
        Agreement::Unavailable => "Crop unavailable",
        Agreement::Crowded => "Overlapping text",
        Agreement::Planned => "Pending",
    }
}

fn reader_name(engine: Option<Engine>) -> String {
    match engine {
        None | Some(Engine::Auto) => "No reading".to_owned(),
        Some(Engine::Paddle) => "PaddleOCR".to_owned(),
        Some(Engine::Tesseract) => "Tesseract".to_owned(),
        Some(Engine::TesseractWith(lang)) => format!("Tesseract {}", lang.as_str()),
        #[cfg(target_os = "macos")]
        Some(Engine::Vision) => "Apple Vision".to_owned(),
        #[cfg(target_os = "macos")]
        Some(Engine::VisionDetect) => "Apple Vision · Detect language".to_owned(),
        #[cfg(target_os = "macos")]
        Some(Engine::VisionFast) => "Apple Vision · Fast".to_owned(),
    }
}

/// Return the page-local source position, never a proposed replacement.
pub(super) fn check(
    t: &mut DefaultTerminal,
    library: &Path,
    p: &Project,
    page: u32,
) -> Result<Option<u32>> {
    let mut start = 0;
    loop {
        let plan = p.check_numbers(
            library,
            NumberCheck {
                page,
                words: vec![],
                from_word: start,
                reader: None,
                include_reading: false,
            },
            |_, _| Ok(()),
        )?;
        if plan.checks.is_empty() {
            ui::notice(
                t,
                "Studio · Check numbers",
                "No flagged numbers in visible, unedited blocks or cells on this page. Other readings can still be wrong.",
            )?;
            return Ok(None);
        }
        let mut entries = vec![format!(
            "Check this batch  ·  {} numbers",
            plan.checks.len()
        )];
        let input = &p.map.input.pages[page as usize - 1];
        for c in &plan.checks {
            let basis = if let Some(d) = &c.dispute {
                use librarian_core::records::AmountReason;
                match d.hold.reason {
                    AmountReason::SignConflict { other_word, .. } => {
                        format!("Check sign against word {other_word}")
                    }
                    AmountReason::DamagedEncoding => {
                        "Check printed digits against font mapping".to_owned()
                    }
                    AmountReason::RaisedPrefix => "Check raised reference".to_owned(),
                    AmountReason::DigitMapping => {
                        "Compare OCR with the displaced source word".to_owned()
                    }
                    AmountReason::ConflictingDigits => "Check conflicting digits".to_owned(),
                    AmountReason::GroupSeparator if d.hold.comma_evidence.is_some() => {
                        "Possible comma · compare with print".to_owned()
                    }
                    AmountReason::GroupSeparator => "Check grouping mark".to_owned(),
                }
            } else {
                match c.confidence {
                    Some(v) => format!("{:.0}% OCR confidence", v * 100.),
                    None if c.origin == librarian_core::layout::Origin::Ocr => {
                        "OCR confidence unavailable".to_owned()
                    }
                    None => "Check PDF font mapping".to_owned(),
                }
            };
            entries.push(format!(
                "Word {}  ·  {}  ·  {basis}",
                c.word,
                shown(&c.source_text(input)?),
            ));
        }
        if plan.next_word.is_some() {
            entries.push("Next batch".to_owned());
        }
        let title = format!("Studio · Check numbers · Page {page}");
        let Some(n) = ui::choose(
            t,
            &title,
            "Choose one number or this batch. Two local crops per number. No edits or AI requests.",
            &entries,
            0,
        )?
        else {
            return Ok(None);
        };
        if n > plan.checks.len() {
            if let Some(next) = plan.next_word {
                start = next;
            }
            continue;
        }
        let selected = if n == 0 {
            vec![]
        } else {
            vec![plan.checks[n - 1].word]
        };
        let Some((_, reader)) = desk::reader(t, Engine::Auto)? else {
            continue;
        };
        let root = library.to_owned();
        let path = p.path().to_path_buf();
        let binding = p.session_binding()?;
        let revision = p.version.revision.clone();
        let options = NumberCheck {
            page,
            words: selected,
            from_word: if n == 0 { start } else { 0 },
            reader: Some(reader),
            include_reading: true,
        };
        let ended = ui::studio_check(
            t,
            &title,
            "Reading source crops locally. Esc stops after the current group.",
            move |tx, cancel| {
                let file = open_bound(&path, binding.as_deref())?;
                ensure!(
                    revision == file.version.revision,
                    librarian_native::studio::ProjectError::Stale
                );
                file.check_numbers(&root, options, |done, total| {
                    ensure!(!cancel.load(Ordering::Relaxed), ui::StudioStopped);
                    let _ = tx.send(format!("Page {page} · {done}/{total} numbers checked"));
                    Ok(())
                })
            },
        )?;
        let ui::Ended::Continue(report) = ended else {
            continue;
        };
        let rows = report
            .checks
            .iter()
            .map(|c| {
                let mut row = format!(
                    "{} · {}{}{} · {}",
                    c.word,
                    if c.dispute.is_some() { "Held · " } else { "" },
                    if c.readings.iter().any(|r| r.possible_missing_sign) {
                        "Check sign · "
                    } else {
                        ""
                    },
                    status(c.status),
                    shown(c.current.as_deref().unwrap_or_default())
                );
                for reading in &c.readings {
                    let words = reading.text.as_deref().unwrap_or_default();
                    row.push_str("  |  ");
                    if words.is_empty() {
                        row.push_str("No text");
                    } else {
                        row.push_str(&words.iter().map(|w| shown(w)).collect::<Vec<_>>().join(" "));
                    }
                }
                row
            })
            .collect::<Vec<_>>();
        if let Some(i) = ui::choose(
            t,
            &format!("{title} · {}", reader_name(report.reader)),
            "Word · Result · Saved text | 200 dpi | 400 dpi. Enter selects the source block. Check signs and notes on the original.",
            &rows,
            0,
        )? {
            return p.confirm_number(&report, page, i).map(Some);
        }
    }
}
