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
    areas: Vec<Rect>,
    pub drawn: bool,
}

pub fn boxed(c: char) -> bool {
    BOXES.contains(c)
}

fn state(name: Option<String>, checked: Option<bool>) -> bool {
    match name.as_deref().map(|name| name.trim_start_matches('/')) {
        Some("" | "Off") | None => checked.unwrap_or(false),
        Some(_) => true,
    }
}

fn typed(value: Option<String>, rows: bool) -> Option<Entry> {
    let value = value.filter(|text| text.len() <= LONGEST && !text.trim().is_empty())?;
    let rows = rows || value.trim().contains(['\r', '\n']);
    Some(Entry::Typed { value, rows })
}

fn entry(field: &PdfFormField<'_>) -> Option<Entry> {
    if let Some(text) = field.as_text_field() {
        return typed(text.value(), text.is_multiline()).filter(|_| !text.is_password());
    }
    if let Some(choice) = field.as_combo_box_field() {
        return typed(choice.value(), false);
    }
    if let Some(list) = field.as_list_box_field() {
        return typed(list.value(), true);
    }
    if let Some(tick) = field.as_checkbox_field() {
        return Some(Entry::Button(state(tick.appearance_stream(), None)));
    }
    let radio = field.as_radio_button_field()?;
    let set = radio.appearance_stream();
    let checked = set.is_none().then(|| radio.is_checked().ok()).flatten();
    Some(Entry::Button(state(set, checked)))
}

pub fn survey(page: &PdfPage<'_>, display: Display) -> Form {
    use PdfPageAnnotationType as A;
    let mut form = Form::default();
    let notes = page.annotations();
    let count = notes.len().min(MAX_ANNOTATION_SLOTS);
    let shown = |kind| matches!(kind, A::Widget | A::XfaWidget | A::FreeText | A::Stamp);
    form.drawn = (0..count).any(|index| {
        notes
            .get(index)
            .is_ok_and(|note| shown(note.annotation_type()) && !note.is_hidden())
    });
    if !form.drawn {
        return form;
    }
    for index in 0..count {
        let Ok(mut note) = notes.get(index) else {
            continue;
        };
        let away = note.is_hidden() || note.is_printable_but_not_viewable();
        let kind = note.annotation_type();
        let found = match kind {
            A::Widget | A::XfaWidget => note.as_form_field().and_then(entry),
            A::FreeText => typed(note.contents(), true),
            _ => None,
        };
        let button = note.as_form_field().is_some_and(|field| {
            use PdfFormFieldType as F;
            matches!(
                field.field_type(),
                F::Checkbox | F::RadioButton | F::PushButton
            )
        });
        let silent = matches!(
            kind,
            A::Highlight
                | A::Underline
                | A::Strikeout
                | A::Squiggly
                | A::Text
                | A::Popup
                | A::FileAttachment
        );
        if away || button || silent {
            let _ = note.set_is_hidden(true);
        } else {
            let _ = note.set_is_printed(true);
        }
        let area = note.bounds().ok().map(|r| {
            display.rect([
                (r.left().value, r.bottom().value),
                (r.right().value, r.bottom().value),
                (r.right().value, r.top().value),
                (r.left().value, r.top().value),
            ])
        });
        let Some(area) = area.filter(|r| r.finite() && r.w > 0.0 && r.h > 0.0) else {
            continue;
        };
        if matches!(kind, A::Widget | A::XfaWidget) && !button {
            form.areas.push(area);
        }
        if let (false, Some(found)) = (away, found) {
            form.entries.push((area, found));
        }
    }
    form
}

fn bare(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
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

fn drawn_from(shown: &str, value: &str) -> bool {
    let mut rest: Vec<char> = value.chars().collect();
    shown.chars().all(|c| {
        let at = rest.iter().position(|other| *other == c);
        at.map(|at| rest.swap_remove(at)).is_some()
    })
}

fn held(words: &[Word], area: &Rect, value: &str) -> Vec<usize> {
    let around = area.grow(1.0);
    let within = |word: &Word| !word.hidden && around.contains_center(&word.bbox);
    let mut held: Vec<usize> = (0..words.len())
        .filter(|&at| within(&words[at]) && !blank(&words[at].text))
        .collect();
    let tokens: Vec<&str> = value.split_whitespace().collect();
    let follows = |a: &Word, b: &Word| {
        a.line == b.line
            && !b.hidden
            && (b.bbox.x - a.bbox.right()).abs() < b.size.max(1.0)
            && tokens.contains(&b.text.as_str())
    };
    while let Some(&last) = held.last()
        && words
            .get(last + 1)
            .is_some_and(|next| follows(&words[last], next))
    {
        held.push(last + 1);
    }
    held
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

    fn typeset(&mut self, value: &str, area: &Rect) {
        let mut seat = self.seat(area);
        let letter = 0.5 * seat.size;
        let fit = ((area.w / letter) as usize).max(1);
        seat.baseline = area.y + 1.1 * seat.size;
        for line in value.split(['\r', '\n']) {
            let mut row = String::new();
            for token in line.split_whitespace().chain([""]) {
                let full = row.chars().count() + token.chars().count() >= fit;
                if !row.is_empty() && (token.is_empty() || full) {
                    let wide = (row.chars().count() as f32 * letter).min(area.w);
                    self.put(&row, area.x, wide, &seat);
                    seat.baseline += 1.2 * seat.size;
                    row.clear();
                }
                if !row.is_empty() {
                    row.push(' ');
                }
                row.push_str(token);
            }
        }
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
        let held = held(self.words, area, value);
        for word in self.words.iter_mut().filter(|word| {
            blank(&word.text)
                && word.bbox.overlap_y(&area.grow(1.0)) > 0.0
                && word.bbox.x.max(area.x) < word.bbox.right().min(area.right())
        }) {
            word.excluded = Some(Exclusion::Filled);
        }
        for &at in &held {
            self.words[at].font = self.font;
        }
        let texts: Vec<&str> = held
            .iter()
            .map(|&at| self.words[at].text.as_str())
            .collect();
        let shown = texts.join(" ");
        let whole = !lettered(&shown) || drawn_from(&bare(&shown), &bare(value));
        let spilled = held
            .iter()
            .any(|&at| self.words[at].bbox.cx() > area.right() + 1.0);
        let sideways = held.iter().any(|&at| self.words[at].rotated);
        if sideways || (leftward(value) && lettered(&shown)) {
            return;
        }
        if !rows {
            self.unite(&held, if whole { value } else { &shown }, area);
        } else if whole && (spilled || bare(&shown).len() < bare(value).len()) {
            self.remove(&held);
            self.typeset(value, area);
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
    for area in &form.areas {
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
