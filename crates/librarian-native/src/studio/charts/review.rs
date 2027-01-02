//! Read-only worksheet for the experimental chart inspector. None of
//! this material is part of the source transcript or an export.
use super::{
    ChartPage, ChartReport, LayoutCharts, PageReading, Proposal, UnitLocation, geometry::Check,
    host,
};
use anyhow::{Context, Result};
use librarian_charts::{Kind, Label, Source};
use std::{
    collections::BTreeMap,
    fmt::{self, Write},
};

// A category or group may appear on many rows. Fail before touching
// stdout if this expansion would produce an oversized worksheet.
#[derive(Default)]
struct Sheet(String);

impl Write for Sheet {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.0.len().saturating_add(s.len()) > 4 * 1024 * 1024 {
            return Err(fmt::Error);
        }
        self.0.push_str(s);
        Ok(())
    }
}

impl Sheet {
    // Keep a PDF label on one line, inside its own cell. Do not let it
    // introduce active markup, a terminal escape or a direction override.
    fn text(&mut self, s: &str) -> fmt::Result {
        let mut prior_digit = false;
        for ch in s.chars() {
            match ch {
                '\t' | '\r' | '\n' | '\u{2028}' | '\u{2029}' => self.write_char(' ')?,
                '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}' => write!(self, "⟦U+{:04X}⟧", ch as u32)?,
                '.' if prior_digit => self.write_char('.')?,
                c if c.is_control() => write!(self, "⟦U+{:04X}⟧", c as u32)?,
                c if c.is_ascii_punctuation()
                    && !matches!(c, '%' | ',' | '-' | '+' | '(' | ')' | '\'') =>
                {
                    write!(self, "&#{};", c as u32)?;
                }
                c => self.write_char(c)?,
            }
            prior_digit = ch.is_ascii_digit();
        }
        Ok(())
    }

    fn slots(&mut self, ids: &[u32]) -> fmt::Result {
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                self.write_str(", ")?;
            }
            write!(self, "{id}")?;
        }
        Ok(())
    }

    fn label(&mut self, l: &Label) -> fmt::Result {
        self.text(&l.text)?;
        if l.words.is_empty() {
            return self.write_str(" *(inferred)*");
        }
        self.write_str(" (")?;
        self.slots(&l.words)?;
        self.write_str(")")
    }

    fn proposal(&mut self, p: &Proposal) -> fmt::Result {
        let chart = &p.unverified_series;
        if let Some(t) = &chart.title {
            self.write_str("**Proposed title** ")?;
            self.label(t)?;
            self.write_str("\n\n")?;
        }
        if !chart.markers.is_empty() {
            writeln!(
                self,
                "{} painted marks. Marks can overlap or belong to a key. No quantities are inferred from this count.\n",
                chart.markers.len()
            )?;
        }
        if chart.reading_rotation != 0 {
            writeln!(
                self,
                "Read axes after rotating the page {}° clockwise. Locations use the original page.\n",
                chart.reading_rotation
            )?;
        }
        for (i, axis) in chart.axes.iter().enumerate() {
            write!(self, "**Axis {i}** ")?;
            self.text(&axis.side)?;
            if axis.log {
                self.write_str(" · logarithmic")?;
            }
            if let Some(t) = &axis.title {
                self.write_str(" · ")?;
                self.label(t)?;
            }
            if !axis.words.is_empty() {
                self.write_str(" · tick slots ")?;
                self.slots(&axis.words)?;
            }
            self.write_str("\n\n")?;
        }
        // A unit mentioned in a heading is never appended to a value.
        // Values already show their own printed notation in the rows.
        for cue in &p.unit_evidence {
            match cue.at {
                UnitLocation::Title => self.write_str("- Title")?,
                UnitLocation::SeriesName { series } => write!(self, "- Series {series} label")?,
                UnitLocation::AxisTitle { axis } => write!(self, "- Axis {axis} title")?,
                UnitLocation::Tick { axis } => write!(self, "- Axis {axis} tick")?,
                UnitLocation::SeriesGroup { series } => write!(self, "- Series {series} panel")?,
                UnitLocation::Value { .. } => continue,
            }
            self.write_str(" mentions ")?;
            self.text(&cue.unit)?;
            self.write_str(" (")?;
            self.slots(&cue.words)?;
            self.write_str(")\n")?;
        }
        let mut intervals = BTreeMap::new();
        if let Some(Check::Estimated { marks, .. }) = &p.bar_check {
            for mark in marks {
                let (address, interval, note) = mark.assessment();
                intervals.insert(address, (interval, note));
            }
            self.write_str("\nBar intervals describe painted endpoints in axis units. Inside and outside refer to the number in JSON before display rounding. The intervals do not establish the underlying data or the label assignments.\n")?;
        } else if let Some(Check::Unavailable { reason }) = &p.bar_check {
            writeln!(
                self,
                "\n**Bar check unavailable** · {}\n",
                reason.explanation()
            )?;
        }
        if chart.series.is_empty() && chart.markers.is_empty() {
            self.write_str("\nNo series readings are available.\n")?;
        }
        for (i, s) in chart.series.iter().enumerate() {
            let kind = match s.kind {
                Kind::Bar => "bar",
                Kind::StackedBar => "stacked bar",
                Kind::Line => "line",
                Kind::Area => "area",
                Kind::Scatter => "scatter",
                Kind::Pie => "pie",
            };
            write!(self, "\n### Series {i} · {kind}")?;
            if let Some(a) = s.axis_index {
                write!(self, " · axis {a}")?;
            } else if s.values.iter().flatten().any(|v| v.bar.is_some()) {
                self.write_str(" · no axis assigned")?;
            }
            self.write_str("\n\n")?;
            self.write_str("**Proposed name** ")?;
            if let Some(group) = &s.group {
                self.label(group)?;
                self.write_str(" / ")?;
            }
            if let Some(name) = &s.name {
                self.label(name)?;
            } else {
                self.write_str("*No assigned name*")?;
            }
            self.write_str("\n\n")?;
            if s.values.is_empty() {
                continue;
            }
            self.write_str("| Index | Proposed category and key | Printed | Value slots | Estimate | Endpoint check |\n| --- | --- | --- | --- | --- | --- |\n")?;
            let mut keys = BTreeMap::new();
            for (j, v) in s.values.iter().enumerate() {
                write!(self, "| {j} | ")?;
                if let Some(c) = chart.categories.get(j) {
                    if let Some(group) = &c.group {
                        self.label(group)?;
                        self.write_str(" / ")?;
                    }
                    if c.label.text.trim().is_empty() {
                        self.write_str("*Unassigned*")?;
                    } else {
                        self.label(&c.label)?;
                    }
                } else {
                    self.write_str("*Unassigned*")?;
                }
                if let Some(bar) = v.as_ref().and_then(|v| v.bar.as_ref())
                    && let Some(key) = &bar.legend
                {
                    self.write_str(" · key ")?;
                    // A key may describe multiple bars. Its source slots
                    // occur only on the first use of that ink in this series.
                    if !key.words.is_empty() {
                        keys.entry(bar.ink).or_insert((j, key.text.as_str()));
                        self.label(key)?;
                    } else if let Some(&(at, text)) = keys.get(&bar.ink)
                        && key.text == text
                    {
                        self.text(text)?;
                        write!(self, " (see key at index {at})")?;
                    } else {
                        self.write_str("*No local citation* ")?;
                        self.text(&key.text)?;
                    }
                }
                if let Some(v) = v {
                    match v.source {
                        Source::Printed => {
                            self.write_str(" | ")?;
                            self.text(&v.text)?;
                            self.write_str(" | ")?;
                            self.slots(&v.words)?;
                            self.write_str(" | — | ")?;
                        }
                        Source::Measured => {
                            self.write_str(" | — | — | ≈ ")?;
                            self.text(&v.text)?;
                            self.write_str(" | ")?;
                        }
                    }
                } else {
                    self.write_str(" | *Unresolved* | — | — | ")?;
                }
                if let Some(([lo, hi], note)) = intervals.get(&(i, j)) {
                    write!(self, "{lo} to {hi} · {note}")?;
                } else {
                    self.write_str("—")?;
                }
                self.write_str(" |\n")?;
            }
        }
        Ok(())
    }
}

impl PageReading {
    fn append(&self, out: &mut Sheet, source: &str, identity: &str, digest: &str) -> fmt::Result {
        writeln!(out, "# Chart review · PDF page {}\n", self.page)?;
        out.write_str("**Unverified.** Check each label, unit, sign and series against the page. Estimates come from drawing geometry. A dash or an unresolved entry never supplies a zero.\n\n")?;
        out.write_str("Parentheses after labels give original word slots. Slot, region, axis, series and category indices start at zero. Coordinates are page points from the upper left. Keep this worksheet separate from the transcript.\n\n")?;
        out.write_str("Source BLAKE3 ")?;
        out.text(source)?;
        writeln!(out, "  ")?;
        out.write_str(identity)?;
        out.text(digest)?;
        writeln!(
            out,
            "\n\n{} proposed regions · {} rejected candidates\n",
            self.observations.len(),
            self.rejected
        )?;
        if self.observations.is_empty() {
            out.write_str(
                "No reviewable regions were found. The page may still contain charts.\n",
            )?;
        }
        for (j, r) in self.observations.iter().enumerate() {
            let b = r.bbox;
            writeln!(
                out,
                "## Region {j} · x {:.1}, y {:.1} · {:.1} × {:.1}\n",
                b.x, b.y, b.w, b.h
            )?;
            writeln!(
                out,
                "{} cited · {} measured · {} unresolved\n",
                r.cited, r.measured, r.unresolved
            )?;
            if r.rendered_rows.is_some() {
                out.write_str("Rows located in two page renders. Percentages come from the printed text. Check the label beside each bar. The bar lengths are uncalibrated.\n\n")?;
            }
            if let Some(p) = &r.experimental {
                out.proposal(p)?;
            } else {
                out.write_str("No series worksheet is available for this region. Inspect the original print.\n")?;
            }
            out.write_char('\n')?;
        }
        Ok(())
    }
}

impl ChartReport {
    /// Build an internal worksheet with the revision of the original capture.
    pub fn review_markdown(&self) -> Result<String> {
        let mut sheet = Sheet::default();
        host::check()?;
        self.reading
            .append(&mut sheet, &self.source_blake3, "Revision ", &self.revision)
            .context("Chart review exceeds the worksheet size limit")?;
        host::check()?;
        Ok(sheet.0)
    }
}

impl LayoutCharts {
    /// Keep all page outcomes. A stop contains no proposed text or numbers.
    pub fn review_markdown(&self) -> Result<String> {
        let mut sheet = Sheet::default();
        let write = |out: &mut Sheet| -> fmt::Result {
            for (i, r) in self.pages.iter().enumerate() {
                if i != 0 {
                    out.write_str("\n\n")?;
                }
                match r {
                    ChartPage::Inspected(p) => p.append(
                        out,
                        &self.source_blake3,
                        "Layout BLAKE3 ",
                        &self.layout_blake3,
                    )?,
                    ChartPage::Unavailable { page, reason } => {
                        writeln!(out, "# Chart review · PDF page {page}\n")?;
                        writeln!(out, "**Unavailable.** {}\n", reason.explanation())?;
                        writeln!(
                            out,
                            "Source BLAKE3 {}  \nLayout BLAKE3 {}\n",
                            self.source_blake3, self.layout_blake3
                        )?;
                    }
                }
            }
            Ok(())
        };
        host::check()?;
        write(&mut sheet)
            .context("Chart review exceeds the worksheet size limit. Select fewer pages.")?;
        host::check()?;
        Ok(sheet.0)
    }
}
