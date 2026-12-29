use super::{Display, Word};
use librarian_core::layout::{Exclusion, MAX_ANNOTATION_SLOTS, Rect};
use pdfium_render::prelude::*;

const TICKED: &str = "☒";
const CLEAR: &str = "☐";
const BOXES: &str = "□☐❏❐❑❒◻▢⬜○◯◦";
const LONGEST: usize = 100_000;
const EDGE: f32 = 2.0;
const TOUCH: f32 = 0.5;

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Typed { value: String, rows: bool },
    Button(bool),
}

#[derive(Default)]
pub struct Form {
    entries: Vec<(Rect, Entry)>,
    readings: Vec<(Rect, bool)>,
    pub drawn: bool,
    pub omitted_widgets: u32,
}

pub fn boxed(c: char) -> bool {
    BOXES.contains(c)
}

// Read the widget's appearance selector only. A missing selector is unknown.
// Do not consult a group's /V or copy an export name into the transcript.
fn mark(name: Option<String>) -> Option<Entry> {
    let name = name?;
    let name = name.strip_prefix('/').unwrap_or(&name);
    if name.trim().is_empty()
        || name.len() > 256
        || name.contains(char::is_control)
        || name.contains('\u{fffd}')
    {
        return None;
    }
    Some(Entry::Button(name != "Off"))
}

fn typed(value: Option<String>, rows: bool) -> Option<Entry> {
    let value = value.filter(|text| text.len() <= LONGEST && !text.trim().is_empty())?;
    Some(Entry::Typed { value, rows })
}

fn area(note: &PdfPageAnnotation<'_>, display: Display) -> Option<Rect> {
    let r = note.bounds().ok()?;
    let (x0, y0, x1, y1) = (
        r.left().value,
        r.bottom().value,
        r.right().value,
        r.top().value,
    );
    if ![x0, y0, x1, y1].into_iter().all(f32::is_finite) {
        return None;
    }
    let rect = display.rect([(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    // PDF rectangles may use either pair of opposite corners.
    (rect.finite()
        && rect.w > 0.
        && rect.h > 0.
        && x0.min(x1) >= display.left
        && x0.max(x1) <= display.right
        && y0.min(y1) >= display.bottom
        && y0.max(y1) <= display.top)
        .then_some(rect)
}

fn control(form: &mut Form, rect: Rect, field: &PdfFormField<'_>) -> bool {
    if !field.is_exported_on_submit() {
        return false;
    }
    if let Some(t) = field.as_text_field() {
        if t.is_password() {
            return false;
        }
        form.readings.push((rect, t.is_multiline()));
        return true;
    }
    if field.as_combo_box_field().is_some() || field.as_list_box_field().is_some() {
        form.readings
            .push((rect, field.as_list_box_field().is_some()));
        return true;
    }
    if let Some(entry) = field
        .as_checkbox_field()
        .and_then(|c| mark(c.appearance_stream()))
        .or_else(|| {
            field
                .as_radio_button_field()
                .and_then(|r| mark(r.appearance_stream()))
        })
    {
        form.entries.push((rect, entry));
    }
    // Print the signature's appearance only. No signature or group payload.
    field.field_type() == PdfFormFieldType::Signature
}

// Inspect by index. The iterator can stop at an unreadable slot. Check
// the subtype before visibility, without changing annotation flags.
fn inspect(
    page: &PdfPage<'_>,
    number: u32,
    mut visit: impl FnMut(PdfPageAnnotationIndex, PdfPageAnnotationType),
) -> anyhow::Result<()> {
    use PdfPageAnnotationType as A;
    use anyhow::Context;
    let notes = page.annotations();
    anyhow::ensure!(
        notes.len() <= MAX_ANNOTATION_SLOTS,
        "Incomplete annotation check on page {number}. Inspect this PDF in Studio."
    );
    for index in 0..notes.len() {
        let note = notes.get(index).with_context(|| {
            format!("Incomplete annotation check on page {number}. Inspect this PDF in Studio.")
        })?;
        let kind = note.annotation_type();
        anyhow::ensure!(
            kind != A::Redacted,
            "Page {number} has a redaction annotation. Inspect a private project in Studio."
        );
        visit(index, kind);
    }
    Ok(())
}

/// Older workflows can reuse observations or begin editing while the
/// remaining pages are still being extracted. Check the entire retained
/// input before either can start. A candidate cover may render a small
/// comparison window. No stored field values enter the check.
pub(crate) fn check_source_annotations(
    pdf: &PdfDocument<'_>,
    mut checkpoint: impl FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    use anyhow::Context;
    let pages = pdf.pages();
    for index in 0..pages.len() {
        checkpoint()?;
        let number = index as u32 + 1;
        let page = pages.get(index).with_context(|| {
            format!("Incomplete annotation check on page {number}. Inspect this PDF in Studio.")
        })?;
        inspect(&page, number, |_, _| {})?;
        super::paint::require_visible(
            &page,
            super::page_geometry(&page).2,
            number,
            &mut checkpoint,
        )?;
    }
    checkpoint()
}

pub fn survey(
    page: &PdfPage<'_>,
    display: Display,
    number: u32,
    check: &mut dyn FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<Form> {
    use PdfPageAnnotationType as A;
    let mut form = Form::default();
    let notes = page.annotations();
    let mut has_appearance = false;
    let mut candidates = Vec::new();
    inspect(page, number, |index, kind| {
        if !matches!(kind, A::Link) {
            has_appearance |= matches!(kind, A::Widget | A::XfaWidget | A::FreeText | A::Stamp);
            candidates.push(index);
        }
    })?;
    // Check original draw order before any annotation mutation or flattening.
    super::paint::require_visible(page, display, number, check)?;
    if !has_appearance {
        return Ok(form);
    }
    // Flattening applies to the whole page. Do not force a non-printing
    // annotation into print, or proceed on an incomplete survey.
    anyhow::ensure!(
        candidates.len() <= librarian_core::layout::MAX_OVERLAY_ITEMS,
        "Too many annotations on page {number} for flattening. Inspect this PDF in Studio."
    );
    for index in candidates {
        let mut note = notes.get(index)?;
        if note.is_hidden() {
            continue;
        }
        let kind = note.annotation_type();
        let entries = form.entries.len();
        let visible = note.is_printed()
            && !note.is_invisible_if_unsupported()
            && !note.is_printable_but_not_viewable();
        let printable = visible
            && area(&note, display).is_some_and(|rect| match kind {
                A::Widget => note
                    .as_form_field()
                    .is_some_and(|f| control(&mut form, rect, f)),
                A::FreeText | A::Stamp => true,
                _ => false,
            });
        if printable {
            form.drawn = true;
        } else if note.is_printed() {
            note.set_is_hidden(true)?;
            // A checkbox or radio with a usable mark is still represented by fill().
            if matches!(kind, A::Widget | A::XfaWidget) && form.entries.len() == entries {
                form.omitted_widgets += 1;
            }
        }
    }
    Ok(form)
}

fn lettered(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

fn leftward(text: &str) -> bool {
    text.chars().any(
        |c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'),
    )
}

fn blank(text: &str) -> bool {
    text.chars().count() >= 3
        && text
            .chars()
            .all(|c| matches!(c, '.' | '_' | '…' | '·' | '-'))
}

// Populate the layout helper from the appearance glyphs the parser
// actually found. No field value or annotation body is an input here.
// A clipped, blank or missing appearance cannot supply an extra answer.
pub fn readings(form: &mut Form, words: &[Word]) {
    if form.readings.len().saturating_mul(words.len()) > 4_000_000 {
        return;
    }
    for (i, &(area, multiline)) in form.readings.iter().enumerate() {
        if form
            .readings
            .iter()
            .enumerate()
            .any(|(j, (other, _))| i != j && area.intersection_area(other) > 0.)
            || form
                .entries
                .iter()
                .any(|(other, _)| area.intersection_area(other) > 0.)
        {
            continue;
        }
        let held = held(words, &area);
        let Some(&first) = held.first() else {
            continue;
        };
        if held.iter().any(|&i| {
            words[i].rotated || words[i].excluded.is_some() || !area.contains_center(&words[i].bbox)
        }) {
            continue;
        }
        let rows = multiline || held.iter().any(|&i| words[i].line != words[first].line);
        let value = held
            .iter()
            .map(|&i| words[i].text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(printed) = typed(Some(value), rows) {
            form.entries.push((area, printed));
        }
    }
}

fn held(words: &[Word], area: &Rect) -> Vec<usize> {
    let around = area.grow(1.0);
    (0..words.len())
        .filter(|&i| {
            let word = &words[i];
            !word.hidden && around.contains_center(&word.bbox) && !blank(&word.text)
        })
        .collect()
}

struct Seat {
    size: f32,
    baseline: f32,
}

struct Sheet<'w> {
    words: &'w mut Vec<Word>,
    font: u32,
    line: u32,
}

impl Sheet<'_> {
    fn seat(&self, area: &Rect) -> Seat {
        let foot = area.bottom() - 0.25 * area.h;
        let label = self
            .words
            .iter()
            .filter(|word| word.font != self.font && !word.hidden && !word.rotated)
            .filter(|word| lettered(&word.text) && area.h < 3.0 * word.size)
            .filter(|word| {
                let level = word.baseline;
                level > area.y + 0.3 * area.h && level < area.bottom() + 0.4 * area.h
            })
            .filter_map(|word| {
                let apart = (word.bbox.x - area.right()).max(area.x - word.bbox.right());
                let drop = (word.baseline - foot).abs();
                (apart < 300.0).then_some((apart.max(0.0) + 4.0 * drop, word))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match label {
            Some((_, word)) => Seat {
                size: word.size,
                baseline: word.baseline,
            },
            None => {
                let size = (0.7 * area.h).clamp(4.0, 11.0);
                Seat {
                    size,
                    baseline: foot.min(area.y + 1.2 * size),
                }
            }
        }
    }

    fn put(&mut self, text: &str, x: f32, wide: f32, seat: &Seat) {
        self.words.push(Word {
            text: text.to_owned(),
            bbox: Rect::new(x, seat.baseline - 0.75 * seat.size, wide, 0.8 * seat.size),
            font: self.font,
            size: seat.size,
            line: self.line,
            baseline: seat.baseline,
            confidence: 1.0,
            ..Word::default()
        });
        self.line += 1;
    }

    fn unite(&mut self, held: &[usize], text: &str, area: &Rect) {
        let seat = self.seat(area);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some((&first, rest)) = held.split_first() else {
            let wide = (0.5 * seat.size * text.chars().count() as f32).min(area.w);
            self.put(&text, area.x, wide, &seat);
            return;
        };
        let mut bbox = rest.iter().fold(self.words[first].bbox, |all, &at| {
            all.union(&self.words[at].bbox)
        });
        bbox.w = bbox.w.min((area.right() - bbox.x).max(seat.size));
        let word = &mut self.words[first];
        word.text = text;
        word.bbox = bbox;
        word.scripts.clear();
        word.superscript_start = None;
        if (word.baseline - seat.baseline).abs() < 0.6 * word.size {
            word.bbox.y += seat.baseline - word.baseline;
            word.baseline = seat.baseline;
        }
        self.remove(rest);
    }

    fn remove(&mut self, held: &[usize]) {
        for &at in held.iter().rev() {
            self.words.remove(at);
        }
    }

    fn typed(&mut self, value: &str, rows: bool, area: &Rect) {
        let held = held(self.words, area);
        for word in self.words.iter_mut().filter(|word| {
            blank(&word.text)
                && word.bbox.overlap_y(&area.grow(1.0)) > 0.0
                && word.bbox.x.max(area.x) < word.bbox.right().min(area.right())
        }) {
            word.excluded = Some(Exclusion::Filled);
        }
        for &at in &held {
            // A field value owns its text, independent of the glyphs it covers.
            self.words[at].tabular_digits.clear();
            self.words[at].font = self.font;
        }
        if !rows && !leftward(value) && !held.iter().any(|&i| self.words[i].rotated) {
            self.unite(&held, value, area);
        }
    }

    fn button(&mut self, set: bool, area: &Rect) {
        let mark = if set { TICKED } else { CLEAR };
        let around = area.grow(1.0);
        let printed = self.words.iter_mut().find(|word| {
            let mut letters = word.text.chars();
            around.contains_center(&word.bbox)
                && letters.next().is_some_and(|c| BOXES.contains(c))
                && letters.next().is_none()
        });
        if let Some(word) = printed {
            word.tabular_digits.clear();
            word.text = mark.to_owned();
            return;
        }
        let seat = self.seat(area);
        let wide = area.w.min(seat.size);
        self.put(mark, area.x, wide, &seat);
    }
}

pub fn unframe(form: &Form, rules: &mut Vec<Rect>) -> Vec<Rect> {
    let mut frames = Vec::new();
    for (area, _) in &form.readings {
        let around = area.grow(EDGE);
        let within = |rule: &Rect| {
            rule.x >= around.x
                && rule.right() <= around.right()
                && rule.y >= around.y
                && rule.bottom() <= around.bottom()
        };
        let own: Vec<usize> = (0..rules.len()).filter(|&at| within(&rules[at])).collect();
        let side = |across: bool, place: f32| {
            own.iter().any(|&at| {
                let rule = &rules[at];
                let (level, long, whole) = if across {
                    (rule.cy(), rule.w, area.w)
                } else {
                    (rule.cx(), rule.h, area.h)
                };
                (level - place).abs() <= EDGE && long >= 0.8 * whole
            })
        };
        let boxed = side(true, area.y)
            && side(true, area.bottom())
            && side(false, area.x)
            && side(false, area.right());
        if !boxed {
            continue;
        }
        let outline = own
            .iter()
            .fold(rules[own[0]], |all, &at| all.union(&rules[at]));
        let joined = rules.iter().enumerate().any(|(at, rule)| {
            !own.contains(&at)
                && rule.x <= outline.right() + TOUCH
                && rule.right() >= outline.x - TOUCH
                && rule.y <= outline.bottom() + TOUCH
                && rule.bottom() >= outline.y - TOUCH
        });
        if !joined {
            for at in own.into_iter().rev() {
                frames.push(rules.remove(at));
            }
        }
    }
    frames
}

pub fn fill(form: &Form, words: &mut Vec<Word>, font: impl FnOnce() -> u32) {
    if form.entries.is_empty() {
        return;
    }
    let line = words.iter().map(|word| word.line + 1).max().unwrap_or(0);
    let font = font();
    let mut sheet = Sheet { words, font, line };
    for (area, entry) in &form.entries {
        match entry {
            Entry::Typed { value, rows } => sheet.typed(value, *rows, area),
            Entry::Button(set) => sheet.button(*set, area),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: f32, w: f32) -> Word {
        Word {
            text: text.into(),
            bbox: Rect::new(x, 92.0, w, 8.0),
            size: 10.0,
            baseline: 100.0,
            ..Word::default()
        }
    }

    #[test]
    fn stored_answers_reach_the_line_they_were_given_on() {
        let typed = |value: &str, x| {
            let entry = typed(Some(value.into()), false).unwrap();
            (Rect::new(x, 88.0, 120.0, 16.0), entry)
        };
        let form = Form {
            entries: vec![
                typed("Ruth Abernathy", 110.0),
                typed("27 Quarry Road", 300.0),
                (Rect::new(440.0, 91.0, 10.0, 10.0), Entry::Button(true)),
            ],
            ..Form::default()
        };
        let mut words = vec![
            word("Name:", 72.0, 30.0),
            word("________", 110.0, 100.0),
            word("27", 300.0, 12.0),
            word("Qua", 315.0, 18.0),
            word("☐", 441.0, 8.0),
            word("Served", 455.0, 30.0),
        ];
        fill(&form, &mut words, || 1);
        words.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let kept = words.iter().filter(|word| word.excluded.is_none());
        let read: Vec<(&str, f32)> = kept.map(|w| (w.text.as_str(), w.baseline)).collect();
        let answers = ["Name:", "Ruth Abernathy", "27 Quarry Road", "☒", "Served"];
        assert_eq!(read, answers.map(|text| (text, 100.0)));
        assert_eq!(words.len(), 6);
    }
}
