use super::{
    package::{Reading, Xml},
    styles::Styles,
};
use std::collections::{HashMap, HashSet};

const DEPTH: usize = 9;

#[derive(Clone, Debug)]
struct Level {
    start: u32,
    format: String,
    text: String,
    restart: Option<u8>,
    style: Option<String>,
    legal: bool,
}

type Levels = [Option<Level>; DEPTH];

struct List {
    shape: String,
    changed: Levels,
    starts: [Option<u32>; DEPTH],
}

#[derive(Default)]
pub struct Numbering {
    shapes: HashMap<String, Levels>,
    lists: HashMap<String, List>,
    counters: HashMap<String, [Option<u32>; DEPTH]>,
    begun: HashSet<(String, usize)>,
}

pub enum Label {
    Bullet,
    Text(String),
}

fn level(node: Xml<'_>) -> Option<(usize, Level)> {
    let depth: usize = node.value("ilvl")?.trim().parse().ok()?;
    let value = |name: &str| node.part(name).and_then(|n| n.value("val"));
    let format = value("numFmt").or_else(|| {
        node.parts()
            .find(|n| n.is("AlternateContent"))
            .and_then(|n| n.part("Fallback"))
            .and_then(|n| n.part("numFmt"))
            .and_then(|n| n.value("val"))
    });
    (depth < DEPTH).then(|| {
        (
            depth,
            Level {
                start: value("start")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0),
                format: format.unwrap_or("decimal").to_owned(),
                text: value("lvlText").unwrap_or_default().to_owned(),
                restart: value("lvlRestart").and_then(|v| v.trim().parse().ok()),
                style: value("pStyle").map(str::to_owned),
                legal: node.on("isLgl").unwrap_or(false),
            },
        )
    })
}

impl Numbering {
    pub fn read(root: Xml<'_>, styles: &Styles) -> Self {
        let mut numbering = Self::default();
        let mut linked = Vec::new();
        for node in root.parts() {
            if node.is("abstractNum") {
                let Some(id) = node.value("abstractNumId") else {
                    continue;
                };
                let mut levels = Levels::default();
                for (depth, found) in node.parts().filter(|n| n.is("lvl")).filter_map(level) {
                    levels[depth] = Some(found);
                }
                numbering.shapes.insert(id.to_owned(), levels);
                if let Some(style) = node.part("numStyleLink").and_then(|n| n.value("val")) {
                    linked.push((id.to_owned(), style.to_owned()));
                }
            } else if node.is("num") {
                let (Some(id), Some(shape)) = (
                    node.value("numId"),
                    node.part("abstractNumId").and_then(|n| n.value("val")),
                ) else {
                    continue;
                };
                let mut list = List {
                    shape: shape.to_owned(),
                    changed: Levels::default(),
                    starts: [None; DEPTH],
                };
                for change in node.parts().filter(|n| n.is("lvlOverride")) {
                    let Some(depth) = change
                        .value("ilvl")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .filter(|depth| *depth < DEPTH)
                    else {
                        continue;
                    };
                    list.starts[depth] = change
                        .part("startOverride")
                        .and_then(|n| n.value("val"))
                        .and_then(|v| v.trim().parse().ok());
                    if let Some((_, found)) = change.part("lvl").and_then(level) {
                        list.changed[depth] = Some(found);
                    }
                }
                numbering.lists.insert(id.to_owned(), list);
            }
        }
        for (id, style) in linked {
            let target = styles
                .list_of(&style)
                .and_then(|list| numbering.lists.get(&list))
                .map(|list| list.shape.clone())
                .filter(|shape| *shape != id);
            if let Some(levels) = target.and_then(|shape| numbering.shapes.get(&shape).cloned()) {
                numbering.shapes.insert(id, levels);
            }
        }
        numbering
    }

    fn level<'a>(&'a self, list: &'a List, depth: usize) -> Option<&'a Level> {
        list.changed[depth]
            .as_ref()
            .or_else(|| self.shapes.get(&list.shape)?[depth].as_ref())
    }

    pub fn depth_of(&self, list: &str, style: &str) -> Option<u8> {
        let list = self.lists.get(list)?;
        (0..DEPTH)
            .find(|depth| {
                self.level(list, *depth)
                    .is_some_and(|level| level.style.as_deref() == Some(style))
            })
            .map(|depth| depth as u8)
    }

    pub fn next(&mut self, id: &str, depth: u8) -> Option<Label> {
        let depth = usize::from(depth).min(DEPTH - 1);
        let list = self.lists.get(id)?;
        let own = self.level(list, depth)?.clone();
        let shape = list.shape.clone();
        let started = list.starts[depth];
        let restarts: Vec<Option<u8>> = (0..DEPTH)
            .map(|at| self.level(list, at).and_then(|level| level.restart))
            .collect();
        let starts: Vec<u32> = (0..DEPTH)
            .map(|at| {
                list.starts[at]
                    .or_else(|| self.level(list, at).map(|level| level.start))
                    .unwrap_or(1)
            })
            .collect();
        let formats: Vec<String> = (0..DEPTH)
            .map(|at| {
                self.level(list, at)
                    .map_or_else(|| "decimal".to_owned(), |level| level.format.clone())
            })
            .collect();
        let first = self.begun.insert((id.to_owned(), depth));
        let counters = self.counters.entry(shape).or_default();
        counters[depth] = Some(match (counters[depth], started) {
            (_, Some(start)) if first => start,
            (Some(last), _) => last.saturating_add(1),
            (None, _) => starts[depth],
        });
        for (at, counter) in counters.iter_mut().enumerate().skip(depth + 1) {
            let kept = match restarts[at] {
                Some(0) => true,
                Some(after) => depth >= usize::from(after),
                None => false,
            };
            if !kept {
                *counter = None;
            }
        }
        if own.format == "bullet" {
            return Some(Label::Bullet);
        }
        let mut label = String::new();
        let mut signs = own.text.chars().peekable();
        while let Some(sign) = signs.next() {
            let place = (sign == '%')
                .then(|| signs.peek().and_then(|c| c.to_digit(10)))
                .flatten()
                .filter(|place| (1..=DEPTH as u32).contains(place));
            let Some(place) = place else {
                label.push(sign);
                continue;
            };
            signs.next();
            let at = place as usize - 1;
            let format = if own.legal && at < depth {
                "decimal"
            } else {
                &formats[at]
            };
            label.push_str(&written(counters[at].unwrap_or(starts[at]), format));
        }
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(Label::Text(label))
    }
}

pub fn roman(mut number: u32) -> String {
    let mut text = String::new();
    if number == 0 || number > 9999 {
        return number.to_string();
    }
    for (value, sign) in [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ] {
        while number >= value {
            text.push_str(sign);
            number -= value;
        }
    }
    text
}

pub fn alphabetic(number: u32) -> String {
    if number == 0 || number > 780 {
        return number.to_string();
    }
    let letter = char::from(b'a' + ((number - 1) % 26) as u8);
    std::iter::repeat_n(letter, 1 + (number as usize - 1) / 26).collect()
}

fn spoken(number: u32) -> String {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    match number {
        0..=19 => ONES[number as usize].to_owned(),
        20..=99 => {
            let ten = TENS[(number / 10) as usize];
            match number % 10 {
                0 => ten.to_owned(),
                one => format!("{ten}-{}", ONES[one as usize]),
            }
        }
        100..=999 => {
            let hundred = format!("{} hundred", ONES[(number / 100) as usize]);
            match number % 100 {
                0 => hundred,
                rest => format!("{hundred} {}", spoken(rest)),
            }
        }
        _ => number.to_string(),
    }
}

fn ranked(number: u32) -> String {
    let words = spoken(number);
    let cut = words.rfind(['-', ' ']).map_or(0, |at| at + 1);
    let (head, last) = words.split_at(cut);
    let last = match last {
        "one" => "first".to_owned(),
        "two" => "second".to_owned(),
        "three" => "third".to_owned(),
        "five" => "fifth".to_owned(),
        "eight" => "eighth".to_owned(),
        "nine" => "ninth".to_owned(),
        "twelve" => "twelfth".to_owned(),
        other => match other.strip_suffix('y') {
            Some(stem) => format!("{stem}ieth"),
            None => format!("{other}th"),
        },
    };
    format!("{head}{last}")
}

fn capital(text: String) -> String {
    let mut signs = text.chars();
    signs.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(signs).collect()
    })
}

pub fn suffixed(number: u32) -> String {
    let ending = match (number % 100, number % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{number}{ending}")
}

fn written(number: u32, format: &str) -> String {
    match format {
        "none" => String::new(),
        "lowerLetter" => alphabetic(number),
        "upperLetter" => alphabetic(number).to_uppercase(),
        "lowerRoman" => roman(number),
        "upperRoman" => roman(number).to_uppercase(),
        "ordinal" => suffixed(number),
        "cardinalText" => capital(spoken(number)),
        "ordinalText" => capital(ranked(number)),
        "decimalZero" => format!("{number:02}"),
        _ => number.to_string(),
    }
}
