//! Whole-page replacement preserves original words outside the reading.
//! Report *spatial* gaps. Even a high score on the same box is not a
//! transcription check, especially across scripts or segmentation changes.
use super::{Exclusion, Origin, PageInput};

pub(super) fn report(page: &PageInput) -> String {
    let lost = page
        .words
        .iter()
        .filter(|w| w.excluded == Some(Exclusion::Undecodable));
    let count = lost.clone().count();
    let mut note = format!("Local OCR replaced undecodable text ({count} source word boxes).");
    let visible = page
        .words
        .iter()
        .filter(|w| w.origin == Origin::Ocr && w.excluded.is_none());
    let readings = visible.clone().count();
    // Bound both comparisons and scratch memory on pathological input.
    if readings == 0 {
        note.push_str(" No local OCR words remain in the reading. Check the original page.");
        return note;
    }
    if count.saturating_mul(readings) > 8_000_000 || readings > 100_000 {
        note.push_str(
            " Coverage was too large to measure. Check the original page before quoting.",
        );
        return note;
    }
    let ink: Vec<_> = visible.collect();
    let (mut missing, mut weak) = (0, 0);
    for word in lost {
        let mut overlap = false;
        let supported = ink.iter().any(|w| {
            let smaller = word.bbox.area().min(w.bbox.area());
            if smaller > 0. && word.bbox.intersection_area(&w.bbox) >= 0.5 * smaller {
                overlap = true;
                w.confidence >= 0.75
            } else {
                false
            }
        });
        if !overlap {
            missing += 1;
        } else if !supported {
            weak += 1;
        }
    }
    if missing + weak > 0 {
        note.push_str(&format!(" {missing} boxes lack a matching OCR region and {weak} have only low-confidence readings."));
        if count >= 8 && missing + weak > count / 2 {
            note.push_str(" Most of the text replacement lacks reliable support.");
        }
    }
    note.push_str(" Check the original page before quoting.");
    note
}
