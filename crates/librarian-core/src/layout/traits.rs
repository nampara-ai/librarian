use super::text::{caption_like, leader, list_marker, section_number, sentence_end};
use super::{Element, Rect, Role};
use std::collections::HashMap;

pub const COUNT: usize = 64;
pub type Traits = [f32; COUNT];

struct Sheet {
    height: f32,
    width: f32,
}

#[derive(Clone, Copy, Default)]
struct Use {
    chars: usize,
    elements: usize,
}

struct Shape {
    chars: usize,
    words: usize,
    letters: f32,
    digits: f32,
    capitals: f32,
    titled: f32,
    italic: f32,
    underline: f32,
    superscript: f32,
}

fn flag(value: bool) -> f32 {
    f32::from(u8::from(value))
}

fn share(part: usize, whole: usize) -> f32 {
    part as f32 / whole.max(1) as f32
}

fn covered(element: &Element, set: impl Fn(&super::Span) -> bool) -> f32 {
    let marked: u32 = element
        .spans
        .iter()
        .filter(|span| set(span))
        .map(|span| span.end - span.start)
        .sum();
    (marked as f32 / element.text.len().max(1) as f32).min(1.0)
}

fn shape(element: &Element) -> Shape {
    let text = element.text.trim();
    let shown: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let letters = shown.iter().filter(|c| c.is_alphabetic()).count();
    let capitals = shown.iter().filter(|c| c.is_uppercase()).count();
    let long: Vec<&str> = text
        .split_whitespace()
        .filter(|word| word.chars().filter(|c| c.is_alphabetic()).count() >= 4)
        .collect();
    let titled = long
        .iter()
        .filter(|word| {
            word.chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(char::is_uppercase)
        })
        .count();
    Shape {
        chars: text.chars().count(),
        words: text.split_whitespace().count(),
        letters: share(letters, shown.len()),
        digits: share(
            shown.iter().filter(|c| c.is_ascii_digit()).count(),
            shown.len(),
        ),
        capitals: share(capitals, letters),
        titled: share(titled, long.len()),
        italic: covered(element, |span| span.italic),
        underline: covered(element, |span| span.underline),
        superscript: covered(element, |span| span.superscript),
    }
}

fn style(element: &Element, shape: &Shape) -> (i32, bool, bool, bool) {
    (
        (element.font_size * 2.0).round() as i32,
        element.bold,
        shape.italic > 0.8,
        shape.capitals > 0.8,
    )
}

fn prose(role: Role) -> bool {
    matches!(
        role,
        Role::Title
            | Role::Heading
            | Role::Paragraph
            | Role::ListItem
            | Role::Caption
            | Role::Footnote
    )
}

fn beside(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right()
}

fn level(a: &Rect, b: &Rect) -> bool {
    let shared = a.bottom().min(b.bottom()) - a.y.max(b.y);
    shared > 0.5 * a.h.min(b.h)
}

fn rank(role: Role) -> f32 {
    match role {
        Role::Heading | Role::Title => 1.0,
        Role::Paragraph => 2.0,
        Role::ListItem => 3.0,
        Role::Table => 4.0,
        Role::Caption => 5.0,
        Role::Footnote => 6.0,
        Role::Picture => 7.0,
        Role::Code => 8.0,
        Role::Formula => 9.0,
        _ => 0.0,
    }
}

pub fn eligible(element: &Element) -> bool {
    matches!(
        element.role,
        Role::Heading | Role::Paragraph | Role::ListItem
    ) && !element.text.trim().is_empty()
}

pub fn measure(
    elements: &[Element],
    sheets: &HashMap<u32, (f32, f32)>,
    faces: &[u32],
    body: f32,
    wanted: impl Fn(&Element) -> bool,
) -> Vec<(usize, Traits)> {
    let body = body.max(1.0);
    let shapes: Vec<Shape> = elements.iter().map(shape).collect();
    let mut styles: HashMap<(i32, bool, bool, bool), Use> = HashMap::new();
    let mut bold = 0usize;
    let mut total = 0usize;
    let mut sizes: Vec<(f32, usize)> = Vec::new();
    let mut set: HashMap<u32, usize> = HashMap::new();
    for ((element, shape), face) in elements.iter().zip(&shapes).zip(faces) {
        if !prose(element.role) {
            continue;
        }
        let used = styles.entry(style(element, shape)).or_default();
        used.chars += shape.chars;
        used.elements += 1;
        total += shape.chars;
        *set.entry(*face).or_default() += shape.chars;
        bold += if element.bold { shape.chars } else { 0 };
        sizes.push((element.font_size, shape.chars));
    }
    sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut below = vec![0usize; sizes.len() + 1];
    for (index, (_, chars)) in sizes.iter().enumerate() {
        below[index + 1] = below[index] + chars;
    }
    let within = |size: f32| below[sizes.partition_point(|(known, _)| *known <= size)];
    let mut pages: HashMap<u32, Vec<usize>> = HashMap::new();
    for (index, element) in elements.iter().enumerate() {
        if !element.role.furniture() && element.role != Role::Hidden {
            pages.entry(element.page).or_default().push(index);
        }
    }
    let mut result = Vec::new();
    for (number, members) in &pages {
        let (width, height) = sheets.get(number).copied().unwrap_or((612.0, 792.0));
        let sheet = Sheet {
            width: width.max(1.0),
            height: height.max(1.0),
        };
        for (place, &index) in members.iter().enumerate() {
            let element = &elements[index];
            if !eligible(element) || !wanted(element) {
                continue;
            }
            let own = &shapes[index];
            let text = element.text.trim();
            let bbox = &element.bbox;
            let size = element.font_size.max(1.0);
            let used = styles
                .get(&style(element, own))
                .copied()
                .unwrap_or_default();
            let column = members
                .iter()
                .map(|&other| &elements[other])
                .filter(|other| other.role != Role::Picture && beside(&other.bbox, bbox))
                .fold(*bbox, |all, other| all.union(&other.bbox));
            let mates = members
                .iter()
                .filter(|&&other| {
                    other != index
                        && elements[other].role != Role::Picture
                        && !beside(&elements[other].bbox, bbox)
                        && level(&elements[other].bbox, bbox)
                })
                .count();
            let near = |step: isize| {
                place
                    .checked_add_signed(step)
                    .and_then(|at| members.get(at))
                    .copied()
            };
            let above = members
                .iter()
                .copied()
                .filter(|&other| {
                    elements[other].bbox.cy() < bbox.y && beside(&elements[other].bbox, bbox)
                })
                .max_by(|&a, &b| {
                    elements[a]
                        .bbox
                        .bottom()
                        .total_cmp(&elements[b].bbox.bottom())
                });
            let under = members
                .iter()
                .copied()
                .filter(|&other| {
                    elements[other].bbox.cy() > bbox.bottom() && beside(&elements[other].bbox, bbox)
                })
                .min_by(|&a, &b| elements[a].bbox.y.total_cmp(&elements[b].bbox.y));
            let gap = |other: Option<usize>, down: bool| {
                other.map_or(20.0, |other| {
                    let space = if down {
                        elements[other].bbox.y - bbox.bottom()
                    } else {
                        bbox.y - elements[other].bbox.bottom()
                    };
                    (space / size).clamp(-1.0, 20.0)
                })
            };
            let relation = |other: Option<usize>| -> [f32; 7] {
                other.map_or([0.0, -1.0, -1.0, -1.0, -1.0, -1.0, -1.0], |other| {
                    let (neighbour, shape) = (&elements[other], &shapes[other]);
                    [
                        rank(neighbour.role),
                        neighbour.font_size / size,
                        flag(neighbour.bold),
                        (shape.chars as f32).min(2000.0),
                        shape.capitals,
                        flag(list_marker(&neighbour.text).is_some()),
                        (neighbour.bbox.x - bbox.x) / size,
                    ]
                })
            };
            let first = text.chars().next().unwrap_or(' ');
            let last = text.chars().next_back().unwrap_or(' ');
            let lines = (bbox.h / (1.15 * size)).round().max(1.0);
            let marker = list_marker(text);
            let head = text.split_whitespace().next().unwrap_or("");
            let depth = head
                .trim_end_matches(['.', ')', ':'])
                .split('.')
                .filter(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
                .count();
            let mut traits = vec![
                size / body,
                share(total - within(1.02 * size), total),
                share(within(1.02 * size) - within(0.98 * size), total),
                flag(element.bold),
                share(bold, total),
                share(used.chars, total),
                (used.elements as f32).min(50.0),
                own.italic,
                own.underline,
                own.superscript,
                own.capitals,
                own.titled,
                own.letters,
                own.digits,
                (own.chars as f32).min(2000.0),
                (own.words as f32).min(400.0),
                lines,
                flag(first.is_lowercase()),
                flag(first.is_uppercase()),
                flag(first.is_ascii_digit()),
                flag(last == '.'),
                flag(last == ':'),
                flag(matches!(last, ',' | ';')),
                flag(matches!(last, '?' | '!')),
                flag(sentence_end(text)),
                flag(section_number(text)),
                flag(marker.is_some()),
                depth as f32,
                flag(caption_like(text)),
                flag(leader(text)),
                flag(text.contains(',')),
                flag(text.contains(':')),
                flag(text.contains('@') || text.contains("www.") || text.contains("http")),
                rank(element.role),
                (bbox.x - column.x) / size,
                (column.right() - bbox.right()) / size,
                bbox.w / column.w.max(1.0),
                (bbox.cx() - column.cx()).abs() / size,
                column.w / sheet.width,
                bbox.y / sheet.height,
                (bbox.cx() / sheet.width - 0.5).abs(),
                (mates as f32).min(10.0),
                gap(above, false),
                gap(under, true),
                flag(element.stacked),
                share(place, members.len()),
                share(set.get(&faces[index]).copied().unwrap_or(0), total),
                flag(near(1).is_some_and(|other| faces[other] == faces[index])),
                flag(near(-1).is_some_and(|other| faces[other] == faces[index])),
                (pages.len() as f32).min(50.0),
            ];
            traits.extend(relation(near(-1)));
            traits.extend(relation(near(1)));
            result.push((index, traits.try_into().expect("the traits are counted")));
        }
    }
    result.sort_by_key(|(index, _)| *index);
    result
}
