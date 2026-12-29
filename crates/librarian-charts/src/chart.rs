//! What is known about a chart once it has been read.
use crate::{num::Style, scene::Frame, scene::Ink};
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bar,
    StackedBar,
    Line,
    Area,
    Scatter,
    Pie,
}

/// Text of the page with the words it consists of.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Label {
    pub text: String,
    /// Empty when the text was worked out from its neighbours, such as the
    /// years between two printed ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The number is printed beside the mark.
    Printed,
    /// The number was worked out from the size or place of the mark.
    Measured,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Value {
    pub text: String,
    pub number: f64,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
}

/// What a category without a value means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Empty {
    /// Nothing is drawn, and in this drawing a zero would look the same.
    ZeroOrMissing,
    /// Nothing was found where a zero would have been drawn.
    Missing,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Category {
    pub label: Label,
    /// The group the category belongs to, for axes with two rows of labels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Label>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Series {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Label>,
    /// The panel of the chart the series belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Label>,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<Ink>,
    /// One entry for each category.
    pub values: Vec<Option<Value>>,
    /// The meaning of the entries without a value, if there are any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<Empty>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Axis {
    /// `x`, `y` or `y2`.
    pub side: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Label>,
    pub style: Style,
    pub low: f64,
    pub high: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub log: bool,
    /// Words of the numbers along the axis.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Chart {
    /// The drawing with its labels, without the title.
    pub frame: Frame,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Label>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axes: Vec<Axis>,
    /// Name of the category axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<Label>,
    pub categories: Vec<Category>,
    pub series: Vec<Series>,
    pub confidence: f32,
    /// Many marks agree with an axis or a number, so that this is no grid of
    /// shaded cells.
    #[serde(skip)]
    pub proven: bool,
    /// All words the chart was read from, those of the title included.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
    /// Lines inside the chart that neither the table nor the axes show.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Label>,
}

impl Chart {
    pub fn points(&self) -> usize {
        self.series
            .iter()
            .flat_map(|s| &s.values)
            .filter(|v| v.is_some())
            .count()
    }

    /// How many values are printed in the source, and how many were measured.
    pub fn sources(&self) -> (usize, usize) {
        let values = self.series.iter().flat_map(|s| s.values.iter().flatten());
        let (printed, measured): (Vec<_>, Vec<_>) =
            values.partition(|v| v.source == Source::Printed);
        (printed.len(), measured.len())
    }

    /// Changes every list of words: those of the title, the axes, the table
    /// and the notes.
    pub fn revise(&mut self, mut change: impl FnMut(&mut Vec<u32>)) {
        change(&mut self.words);
        let labels = self
            .title
            .iter_mut()
            .chain(&mut self.corner)
            .chain(&mut self.notes)
            .chain(self.axes.iter_mut().flat_map(|a| &mut a.title))
            .chain(
                self.categories
                    .iter_mut()
                    .flat_map(|c| std::iter::once(&mut c.label).chain(&mut c.group)),
            )
            .chain(
                self.series
                    .iter_mut()
                    .flat_map(|s| s.name.iter_mut().chain(&mut s.group)),
            );
        // The borrows end before the axes and the series are visited again.
        for label in labels {
            change(&mut label.words);
        }
        for axis in &mut self.axes {
            change(&mut axis.words);
        }
        for value in self
            .series
            .iter_mut()
            .flat_map(|s| s.values.iter_mut().flatten())
        {
            change(&mut value.words);
        }
    }
}

/// A cell of the table that shows a chart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    pub words: Vec<u32>,
    pub header: bool,
    pub columns: u32,
    pub rows: u32,
}

impl Cell {
    fn new(label: Option<&Label>, header: bool) -> Self {
        Self {
            text: label.map(|l| l.text.clone()).unwrap_or_default(),
            words: label.map(|l| l.words.clone()).unwrap_or_default(),
            header,
            columns: 1,
            rows: 1,
        }
    }
}

impl Chart {
    /// The data as a table: one row for each category, one column for each
    /// series. Header rows come first. A measured value has "~" before it.
    pub fn table(&self) -> Vec<Vec<Cell>> {
        let outer = self.categories.iter().any(|c| c.group.is_some());
        let panels = self.series.iter().any(|s| s.group.is_some());
        let mut out = Vec::new();
        let mut corner = Cell::new(self.corner.as_ref(), true);
        corner.columns = if outer { 2 } else { 1 };
        if panels {
            corner.rows = 2;
            let mut row = vec![corner.clone()];
            let mut last: Option<&Option<Label>> = None;
            for s in &self.series {
                if last == Some(&s.group)
                    && let Some(cell) = row.last_mut()
                {
                    cell.columns += 1;
                } else {
                    row.push(Cell::new(s.group.as_ref(), true));
                }
                last = Some(&s.group);
            }
            out.push(row);
        }
        let mut head = if panels { Vec::new() } else { vec![corner] };
        head.extend(self.series.iter().map(|s| Cell::new(s.name.as_ref(), true)));
        out.push(head);
        let mut at = 0;
        while at < self.categories.len() {
            let group = &self.categories[at].group;
            let run = self.categories[at..]
                .iter()
                .take_while(|c| &c.group == group)
                .count();
            for row in at..at + run {
                let mut line = Vec::new();
                if outer && row == at {
                    let mut cell = Cell::new(group.as_ref(), true);
                    cell.rows = run as u32;
                    line.push(cell);
                }
                line.push(Cell::new(Some(&self.categories[row].label), true));
                line.extend(self.series.iter().map(|s| match &s.values[row] {
                    Some(v) => Cell {
                        text: match v.source {
                            Source::Printed => v.text.clone(),
                            Source::Measured => format!("~{}", v.text),
                        },
                        words: v.words.clone(),
                        header: false,
                        columns: 1,
                        rows: 1,
                    },
                    None => Cell::new(None, false),
                }));
                out.push(line);
            }
            at += run;
        }
        out
    }
}
