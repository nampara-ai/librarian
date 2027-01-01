//! Whole-page replacement preserves original words outside the reading.
//! Report *spatial* gaps. Even a high score on the same box is not a
//! transcription check, especially across scripts or segmentation changes.
use super::{Exclusion, Origin, PageInput};

pub(super) fn report(page: &PageInput) -> String {
    let lost = page
        .words
        .iter()
        .filter(|w| w.excluded == Some(Exclusion::Undecodable));
    let count = lost.count();
    let mut note = format!("Local OCR replaced undecodable text ({count} source word boxes).");
    let visible = page
        .words
        .iter()
        .filter(|w| w.origin == Origin::Ocr && w.excluded.is_none());
    let readings = visible.clone().count();
    let revisited = visible.clone().filter(|w| w.reread).count();
    if revisited > 0 {
        note.push_str(&format!(
            " A local follow-up read supplied {revisited} words."
        ));
    }
    // Bound both comparisons and scratch memory on pathological input.
    if readings == 0 {
        note.push_str(" No local OCR words remain in the reading. Check the original page.");
        return note;
    }
    let Some((missing, weak)) = crate::layout::decoding::unsupported_boxes(page) else {
        note.push_str(
            " Coverage was too large to measure. Check the original page before quoting.",
        );
        return note;
    };
    if missing + weak > 0 {
        note.push_str(&format!(" {missing} boxes lack sufficient unique OCR coverage and {weak} have insufficient high-confidence coverage."));
        if count >= 8 && missing + weak > count / 2 {
            note.push_str(" Most of the text replacement lacks reliable support.");
        }
    }
    note.push_str(" Check the original page before quoting.");
    note
}
