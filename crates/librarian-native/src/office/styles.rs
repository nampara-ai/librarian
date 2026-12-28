use super::package::{Reading, Xml};
use librarian_core::layout::Placed;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shade {
    Automatic,
    Dark,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ground {
    Highlighted,
    Shaded,
    Light,
}

pub const DARK: i32 = 48;

pub fn dark(color: &str) -> bool {
    color.len() == 6
        && (0..6).step_by(2).all(|at| {
            color
                .get(at..at + 2)
                .and_then(|part| i32::from_str_radix(part, 16).ok())
                .is_some_and(|part| part <= DARK)
        })
}

#[derive(Clone, Default, Debug)]
pub struct Look {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub caps: Option<bool>,
    pub strike: Option<bool>,
    pub hidden: Option<bool>,
    pub underline: Option<bool>,
    pub highlight: Option<bool>,
    pub raised: Option<i8>,
    pub size: Option<u32>,
    pub font: Option<String>,
    pub ink: Option<Shade>,
    pub ground: Option<Ground>,
}

impl Look {
    pub fn read(node: Xml<'_>) -> Self {
        let either = |a: Option<bool>, b: Option<bool>| match (a, b) {
            (Some(a), Some(b)) => Some(a || b),
            (a, b) => a.or(b),
        };
        let value = |name: &str| node.part(name).and_then(|n| n.value("val"));
        let shade = node.part("shd").and_then(|n| n.value("fill"));
        Self {
            bold: node.on("b"),
            italic: node.on("i"),
            caps: node.on("caps"),
            strike: either(node.on("strike"), node.on("dstrike")),
            hidden: node.on("vanish"),
            underline: node.on("u"),
            highlight: node.on("highlight"),
            raised: value("vertAlign").map(|v| match v {
                "superscript" => 1,
                "subscript" => -1,
                _ => 0,
            }),
            size: value("sz")
                .and_then(|v| v.parse::<f32>().ok())
                .map(|v| v as u32),
            font: node
                .part("rFonts")
                .and_then(|n| n.value("ascii").or_else(|| n.value("hAnsi")))
                .map(str::to_owned),
            ink: value("color").map(|color| match color {
                "auto" => Shade::Automatic,
                color if dark(color) => Shade::Dark,
                _ => Shade::Light,
            }),
            ground: match (value("highlight"), shade) {
                (Some("black"), _) => Some(Ground::Highlighted),
                (None | Some("none"), Some(fill)) if dark(fill) => Some(Ground::Shaded),
                (None, None) => None,
                _ => Some(Ground::Light),
            },
        }
    }

    pub fn blackened(&self) -> bool {
        self.ink == Some(Shade::Dark)
            && matches!(self.ground, Some(Ground::Highlighted | Ground::Shaded))
    }

    pub fn doubtful(&self) -> bool {
        matches!(self.ink, None | Some(Shade::Automatic))
            && self.ground == Some(Ground::Highlighted)
    }

    pub fn over(&self, under: &Self) -> Self {
        Self {
            bold: self.bold.or(under.bold),
            italic: self.italic.or(under.italic),
            caps: self.caps.or(under.caps),
            strike: self.strike.or(under.strike),
            hidden: self.hidden.or(under.hidden),
            underline: self.underline.or(under.underline),
            highlight: self.highlight.or(under.highlight),
            raised: self.raised.or(under.raised),
            size: self.size.or(under.size),
            font: self.font.clone().or_else(|| under.font.clone()),
            ink: self.ink.or(under.ink),
            ground: self.ground.or(under.ground),
        }
    }

    fn toggled(&self, paragraph: &Self) -> Self {
        let flip = |a: Option<bool>, b: Option<bool>| match (a, b) {
            (Some(a), Some(b)) => Some(a != b),
            (a, b) => a.or(b),
        };
        Self {
            bold: flip(self.bold, paragraph.bold),
            italic: flip(self.italic, paragraph.italic),
            caps: flip(self.caps, paragraph.caps),
            strike: flip(self.strike, paragraph.strike),
            hidden: flip(self.hidden, paragraph.hidden),
            ..self.over(paragraph)
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Shape {
    pub outline: Option<u8>,
    pub list: Option<String>,
    pub depth: Option<u8>,
    pub break_before: Option<bool>,
    pub placed: Option<Placed>,
}

impl Shape {
    pub fn read(node: Xml<'_>) -> Self {
        let number = |n: Xml<'_>| n.value("val").and_then(|v| v.trim().parse::<u8>().ok());
        let numbering = node.part("numPr");
        Self {
            outline: node.part("outlineLvl").and_then(number),
            list: numbering
                .and_then(|n| n.part("numId"))
                .and_then(|n| n.value("val"))
                .map(|v| v.trim().to_owned()),
            depth: numbering.and_then(|n| n.part("ilvl")).and_then(number),
            break_before: node.on("pageBreakBefore"),
            placed: node
                .part("jc")
                .and_then(|n| n.value("val"))
                .map(|side| match side {
                    "center" => Placed::Center,
                    "right" | "end" => Placed::End,
                    _ => Placed::Start,
                }),
        }
    }

    pub fn over(self, under: Self) -> Self {
        Self {
            outline: self.outline.or(under.outline),
            depth: self.depth.or(if self.list.is_none() {
                under.depth
            } else {
                None
            }),
            list: self.list.or(under.list),
            break_before: self.break_before.or(under.break_before),
            placed: self.placed.or(under.placed),
        }
    }
}

struct Entry {
    id: String,
    name: String,
    based: Option<String>,
    look: Look,
    shape: Shape,
}

#[derive(Default)]
pub struct Styles {
    entries: HashMap<String, Entry>,
    base: Look,
    usual: Option<String>,
}

pub struct Named {
    pub ids: Vec<String>,
    pub names: Vec<String>,
    pub look: Look,
    pub shape: Shape,
}

impl Styles {
    pub fn read(root: Xml<'_>) -> Self {
        let mut styles = Self::default();
        if let Some(base) = root
            .part("docDefaults")
            .and_then(|n| n.part("rPrDefault"))
            .and_then(|n| n.part("rPr"))
        {
            styles.base = Look::read(base);
        }
        for node in root.parts().filter(|n| n.is("style")) {
            let Some(id) = node.value("styleId") else {
                continue;
            };
            if node.value("type") == Some("paragraph")
                && matches!(node.value("default"), Some("1" | "true" | "on"))
            {
                styles.usual = Some(id.to_owned());
            }
            styles.entries.insert(
                id.to_owned(),
                Entry {
                    id: id.to_owned(),
                    name: node
                        .part("name")
                        .and_then(|n| n.value("val"))
                        .unwrap_or(id)
                        .trim()
                        .to_lowercase(),
                    based: node
                        .part("basedOn")
                        .and_then(|n| n.value("val"))
                        .map(str::to_owned),
                    look: node.part("rPr").map(Look::read).unwrap_or_default(),
                    shape: node.part("pPr").map(Shape::read).unwrap_or_default(),
                },
            );
        }
        styles
    }

    fn chain<'a>(&'a self, id: &str) -> Vec<&'a Entry> {
        let mut found = Vec::new();
        let mut next = self.entries.get(id);
        while let Some(entry) = next {
            found.push(entry);
            if found.len() > 24 {
                break;
            }
            next = entry.based.as_ref().and_then(|id| self.entries.get(id));
        }
        found
    }

    fn look(&self, id: &str) -> Look {
        self.chain(id)
            .iter()
            .fold(Look::default(), |look, entry| look.over(&entry.look))
    }

    pub fn paragraph(&self, id: Option<&str>) -> Named {
        let id = id
            .filter(|id| self.entries.contains_key(*id))
            .or(self.usual.as_deref());
        let chain = id.map(|id| self.chain(id)).unwrap_or_default();
        Named {
            ids: chain.iter().map(|entry| entry.id.clone()).collect(),
            names: chain.iter().map(|entry| entry.name.clone()).collect(),
            look: chain
                .iter()
                .fold(Look::default(), |look, entry| look.over(&entry.look)),
            shape: chain.iter().fold(Shape::default(), |shape, entry| {
                shape.over(entry.shape.clone())
            }),
        }
    }

    pub fn run(&self, paragraph: &Look, character: Option<&str>, direct: &Look) -> Look {
        let styled =
            character.map_or_else(|| paragraph.clone(), |id| self.look(id).toggled(paragraph));
        direct.over(&styled).over(&self.base)
    }

    pub fn list_of(&self, id: &str) -> Option<String> {
        self.chain(id)
            .into_iter()
            .find_map(|entry| entry.shape.list.clone())
    }

    pub fn character_name(&self, id: &str) -> Option<&str> {
        self.entries.get(id).map(|entry| entry.name.as_str())
    }
}

pub fn heading(names: &[String]) -> Option<u8> {
    names.iter().find_map(|name| {
        name.strip_prefix("heading ")
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|level| level.parse::<u8>().ok())
            .filter(|level| (1..=9).contains(level))
    })
}
