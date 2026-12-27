use super::{
    Element, Evidence, Role, outline,
    text::{caption_like, leader, list_marker, non_space_chars, section_number, sentence_end},
};
use std::collections::BTreeMap;

const WIDE: usize = 140;
const WORDS: usize = 18;
const LARGE: f32 = 1.15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placed {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Look {
    size: u32,
    bold: bool,
    italic: bool,
    lined: bool,
    caps: bool,
}

struct Page<'a> {
    elements: &'a [Element],
    flow: Vec<usize>,
    looks: BTreeMap<usize, Look>,
    chosen: BTreeMap<usize, Look>,
    body: u32,
}

fn capitals(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic());
    let (mut all, mut cased, mut upper) = (0, 0, 0);
    for c in letters {
        all += 1;
        cased += usize::from(c.is_uppercase() || c.is_lowercase());
        upper += usize::from(c.is_uppercase());
    }
    cased >= 4 && cased == upper && cased * 10 >= all * 6
}

fn width(text: &str) -> usize {
    text.chars().map(|c| 1 + usize::from(c > '\u{2e80}')).sum()
}

fn blanks(text: &str) -> bool {
    let mut last = ' ';
    let mut run = 0;
    leader(text)
        || text.chars().any(|c| {
            run = if c == last { run + 1 } else { 1 };
            last = c;
            match c {
                '…' => run >= 2,
                '_' | '・' => run >= 3,
                '-' | '·' => run >= 4,
                _ => false,
            }
        })
}

fn contact(text: &str) -> bool {
    let digits = |part: &str| part.len() >= 3 && part.chars().all(|c| c.is_ascii_digit());
    text.contains('@')
        || ["http:", "https:", "www."]
            .iter()
            .any(|start| text.contains(start))
        || text
            .split(['-', '.', ' '])
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| digits(pair[0]) && digits(pair[1]) && pair[1].len() == 4)
}

fn filed(text: &str) -> bool {
    let Some((before, after)) = text.split_once([':', '：']) else {
        return false;
    };
    let number = before
        .strip_suffix(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(before)
        .ends_with(|c: char| c.is_ascii_digit());
    let prefix = number && before.split_whitespace().count() <= 3;
    !prefix && !after.trim().is_empty()
}

fn title(text: &str) -> &str {
    let text = text.trim();
    let cut = list_marker(text).or_else(|| {
        section_number(text).then(|| text.find(char::is_whitespace).unwrap_or_default())
    });
    text[cut.unwrap_or_default()..].trim_start()
}

fn numbered(text: &str) -> bool {
    title(text).len() < text.trim().len()
}

impl<'a> Page<'a> {
    fn read(elements: &'a [Element], plain: &[(usize, Placed)]) -> Self {
        let mut page = Self {
            elements,
            flow: (0..elements.len())
                .filter(|&i| {
                    !matches!(
                        elements[i].role,
                        Role::Header
                            | Role::Footer
                            | Role::Footnote
                            | Role::PageNumber
                            | Role::Picture
                    ) && (!elements[i].cells.is_empty() || !elements[i].text.trim().is_empty())
                })
                .collect(),
            looks: BTreeMap::new(),
            chosen: BTreeMap::new(),
            body: 0,
        };
        let mut sizes: BTreeMap<u32, u64> = BTreeMap::new();
        let mut shares: BTreeMap<Look, u64> = BTreeMap::new();
        let (mut all, mut upper) = (0, 0);
        for &(i, _) in plain {
            let element = &elements[i];
            let look = Look {
                size: (element.font_size * 2.0).round() as u32,
                bold: element.bold,
                italic: outline::covered(element, |span| span.italic),
                lined: outline::covered(element, |span| span.underline),
                caps: capitals(&element.text),
            };
            let count = non_space_chars(&element.text);
            *sizes.entry(look.size).or_default() += count;
            *shares
                .entry(Look {
                    caps: false,
                    ..look
                })
                .or_default() += count;
            all += count;
            upper += if look.caps { count } else { 0 };
            page.looks.insert(i, look);
        }
        page.body = sizes
            .iter()
            .max_by_key(|(_, count)| **count)
            .map_or(0, |(size, _)| *size);
        if upper * 5 > all * 2 {
            for look in page.looks.values_mut() {
                look.caps = false;
            }
        }
        for &(i, placed) in plain {
            let Some(look) = page.looks.get(&i).copied() else {
                continue;
            };
            let share = shares
                .get(&Look {
                    caps: false,
                    ..look
                })
                .copied()
                .unwrap_or_default();
            let opens = page.flow.first() == Some(&i);
            let rare = share * 20 <= all * 7;
            if (rare || look.caps || opens) && page.stands(i, look, placed, opens) {
                page.chosen.insert(i, look);
            }
        }
        page
    }

    fn large(&self, look: Look) -> bool {
        look.size as f32 >= self.body as f32 * LARGE
    }

    fn stands(&self, i: usize, look: Look, placed: Placed, opens: bool) -> bool {
        let text = self.elements[i].text.trim();
        let title = title(text);
        let words = title.split_whitespace().count();
        let letters = title.chars().filter(|c| c.is_alphabetic()).count();
        let heavy = look.bold || self.large(look);
        let center = placed == Placed::Center;
        let marked = heavy
            || look.lined && words <= 10
            || look.caps && words <= 12 && (center || words > 1 || letters > 5)
            || center && opens
            || title.starts_with('【') && title.find('】') == Some(title.len() - '】'.len_utf8());
        let closed = title.ends_with([',', ';', '.', '、', '。']) && title.len() == text.len();
        marked
            && placed != Placed::End
            && !text.starts_with(|c: char| "•[☐☑☒□■✓✗".contains(c))
            && letters >= if heavy { 2 } else { 4 }
            && title.chars().count() <= WIDE
            && words <= WORDS
            && title.matches('\n').count() < 2
            && !(title.len() == text.len() && title.starts_with(char::is_lowercase))
            && !(closed || blanks(title) || contact(title) || filed(title) || caption_like(title))
    }

    fn opens(&self, at: usize, look: Look) -> bool {
        let text = self.elements[self.flow[at]].text.trim_end();
        let field = text.ends_with([':', '：']);
        let least = if look.bold || self.large(look) {
            25
        } else {
            40
        };
        for i in self.flow.iter().skip(at + 1).take(3) {
            if self.chosen.contains_key(i) {
                if field {
                    return false;
                }
                continue;
            }
            let next = &self.elements[*i];
            let text = next.text.trim();
            return match next.role {
                Role::Table | Role::Code => true,
                Role::Heading | Role::Title | Role::Caption => !field,
                Role::ListItem => true,
                _ => {
                    numbered(text)
                        || !blanks(text)
                            && (width(text) >= least
                                || sentence_end(text)
                                || text.ends_with([':', '：', ';', '；']))
                }
            };
        }
        false
    }

    fn run(&self, at: usize, look: Look) -> usize {
        let same = |i: &&usize| self.chosen.get(*i) == Some(&look);
        1 + self.flow[at + 1..].iter().take_while(same).count()
            + self.flow[..at].iter().rev().take_while(same).count()
    }

    fn headings(&self) -> Vec<usize> {
        let mut found = Vec::new();
        for (at, i) in self.flow.iter().enumerate() {
            let Some(&look) = self.chosen.get(i) else {
                continue;
            };
            let lone = self.run(at, look) < 3 || numbered(&self.elements[*i].text);
            if lone && self.opens(at, look) {
                found.push(*i);
            }
        }
        if self.looks.len() > 4 && found.len() * 5 > self.looks.len() * 3 {
            found.clear();
        }
        found
    }
}

pub fn headings(elements: &mut [Element], plain: &[(usize, Placed)], pages: usize) {
    let found = Page::read(elements, plain).headings();
    if found.is_empty() {
        return;
    }
    for i in found {
        let element = &mut elements[i];
        element.role = Role::Heading;
        element.evidence = Evidence::Layout;
        element.level = None;
        if element.text.contains('\n') {
            element.text = element.text.replace('\n', " ");
        }
    }
    let titled = elements.iter().any(|e| e.role == Role::Title);
    outline::grade(elements, pages, titled);
}
