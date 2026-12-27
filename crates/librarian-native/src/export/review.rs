//! A short reading list for the edition and a lossless index for the operator.
//! Grouping is a presentation decision only. It cannot clear a finding.
use crate::{extract::notices, store::Library};
use anyhow::{Context, Result, ensure};
use librarian_core::{
    corpus::Segment,
    layout::{Origin, Role},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Unread,
    NoText,
    NativeOverlap,
    UncertainTable,
    RuledTable,
    Other,
    EmbeddedOcr,
    LocalOcr,
}

impl Kind {
    fn general(self) -> bool {
        matches!(self, Self::EmbeddedOcr | Self::LocalOcr)
    }

    fn instruction(self) -> &'static str {
        match self {
            Self::Unread => "Run OCR on the retained image",
            Self::NoText => "OCR found no text. Inspect the retained image",
            Self::NativeOverlap => "OCR matched existing text. Check the image for omissions",
            Self::UncertainTable => "Check uncertain rows and cells against the original",
            Self::RuledTable => "Check ruled table values against the retained image",
            Self::EmbeddedOcr => "Verify embedded OCR against the original",
            Self::LocalOcr => "Verify local OCR against retained images",
            Self::Other => unreachable!("other findings keep their own wording"),
        }
    }
}

// Classify each message, including on blocks that span two source pages.
// Keep unfamiliar wording, page mismatches and notes without layout evidence
// visible in full. A mention of OCR in free text is never enough.
fn classify(block: &Segment, message: &str) -> (Kind, Option<u32>) {
    let Some((number, body)) = message
        .strip_prefix("Page ")
        .and_then(|s| s.split_once(": "))
    else {
        return (Kind::Other, None);
    };
    let Ok(page) = number.parse::<u32>() else {
        return (Kind::Other, None);
    };
    let kind = match body {
        notices::UNREAD => Kind::Unread,
        notices::NO_TEXT => Kind::NoText,
        notices::NATIVE_OVERLAP => Kind::NativeOverlap,
        notices::UNCERTAIN_TABLE => Kind::UncertainTable,
        notices::RULED_TABLE => Kind::RuledTable,
        notices::EMBEDDED_OCR => Kind::EmbeddedOcr,
        notices::LOCAL_OCR => Kind::LocalOcr,
        _ => return (Kind::Other, None),
    };
    if number == page.to_string()
        && block.evidence.iter().any(|e| {
            e.layout_asset.is_some()
                && e.source_page() == Some(page)
                && match kind {
                    Kind::EmbeddedOcr => e.origin == Some(Origin::OcrLayer),
                    Kind::LocalOcr => {
                        e.origin == Some(Origin::Ocr) || e.role == Some(Role::Picture)
                    }
                    _ => true,
                }
        })
    {
        (kind, Some(page))
    } else {
        (Kind::Other, None)
    }
}

#[derive(Serialize)]
struct Finding {
    kind: Kind,
    page: Option<u32>,
    message: String,
}

#[derive(Serialize)]
pub(super) struct Entry {
    block: u64,
    number: u64,
    pages: BTreeSet<u32>,
    findings: Vec<Finding>,
}

#[derive(Default)]
struct Coverage {
    pages: BTreeSet<u32>,
    blocks: u64,
    last: u64,
}

struct Run {
    first: u64,
    last: u64,
    pages: BTreeSet<u32>,
    messages: Vec<String>,
}

#[derive(Default)]
pub(super) struct Summary {
    flagged: u64,
    specific: u64,
    checks: BTreeMap<Kind, BTreeMap<u32, Vec<u64>>>,
    general: BTreeMap<Kind, Coverage>,
    other: Vec<Run>,
}

fn ranges(values: impl IntoIterator<Item = u64>) -> String {
    let mut values = values.into_iter().peekable();
    let mut parts = Vec::new();
    while let Some(first) = values.next() {
        let mut last = first;
        while values
            .next_if(|next| last.checked_add(1) == Some(*next))
            .is_some()
        {
            last += 1;
        }
        parts.push(if first == last {
            first.to_string()
        } else {
            format!("{first}–{last}")
        });
    }
    parts.join(", ")
}

fn pages(numbers: &BTreeSet<u32>) -> String {
    let label = if numbers.len() == 1 { "page" } else { "pages" };
    format!("{label} {}", ranges(numbers.iter().map(|&p| u64::from(p))))
}

impl Summary {
    pub(super) fn record(
        &mut self,
        block: &Segment,
        ordinal: u64,
        entries: Option<&mut Vec<Entry>>,
    ) {
        if block.findings.is_empty() {
            return;
        }
        let number = ordinal + 1;
        self.flagged += 1;
        let mut specific = false;
        let mut other = Vec::new();
        let mut findings = Vec::new();
        for message in &block.findings {
            let (kind, page) = classify(block, message);
            specific |= !kind.general();
            if let Some(page) = page {
                if kind.general() {
                    let seen = self.general.entry(kind).or_default();
                    seen.pages.insert(page);
                    if seen.last != number {
                        seen.blocks += 1;
                        seen.last = number;
                    }
                } else {
                    let ids = self
                        .checks
                        .entry(kind)
                        .or_default()
                        .entry(page)
                        .or_default();
                    if ids.last() != Some(&number) {
                        ids.push(number);
                    }
                }
            } else {
                other.push(message.clone());
            }
            if entries.is_some() {
                findings.push(Finding {
                    kind,
                    page,
                    message: message.clone(),
                });
            }
        }
        self.specific += u64::from(specific);
        let source_pages = || {
            block
                .evidence
                .iter()
                .filter_map(|e| e.source_page())
                .collect::<BTreeSet<_>>()
        };
        if !other.is_empty() {
            let pages = source_pages();
            if let Some(last) = self.other.last_mut()
                && last.last + 1 == number
                && last.messages == other
                && last.pages == pages
            {
                last.last = number;
            } else {
                self.other.push(Run {
                    first: number,
                    last: number,
                    pages,
                    messages: other,
                });
            }
        }
        if let Some(entries) = entries {
            entries.push(Entry {
                block: ordinal,
                number,
                pages: source_pages(),
                findings,
            });
        }
    }

    pub(super) fn lines(self) -> Vec<String> {
        if self.flagged == 0 {
            return Vec::new();
        }
        let mut lines = vec![format!(
            "Flagged blocks — {} with specific findings, {} with only general OCR reminders.",
            self.specific,
            self.flagged - self.specific
        )];
        for (kind, checks) in self.checks {
            let locations = checks
                .into_iter()
                .map(|(page, ids)| {
                    let label = if ids.len() == 1 { "block" } else { "blocks" };
                    format!("p. {page} ({label} {})", ranges(ids))
                })
                .collect::<Vec<_>>();
            for group in locations.chunks(8) {
                lines.push(format!("{} — {}", kind.instruction(), group.join(", ")));
            }
        }
        for run in self.other {
            let mut label = if run.first == run.last {
                format!("Block {}", run.first)
            } else {
                format!("Blocks {}–{}", run.first, run.last)
            };
            if !run.pages.is_empty() {
                label.push_str(&format!(" ({})", pages(&run.pages)));
            }
            for message in run.messages {
                let text = match message.as_str() {
                    "DOCX structure sdt retained as text" => {
                        "Word content control retained as text. Check the original layout."
                    }
                    text => text,
                };
                let text = text.replace(
                    |c: char| {
                        c.is_control()
                            || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                    },
                    " ",
                );
                lines.push(format!("{label} — {text}"));
            }
        }
        for (kind, seen) in self.general {
            let label = if seen.blocks == 1 { "block" } else { "blocks" };
            lines.push(format!(
                "{} — {} {label} on {}",
                kind.instruction(),
                seen.blocks,
                pages(&seen.pages)
            ));
        }
        lines
    }
}

#[derive(Serialize)]
pub struct Report {
    schema: &'static str,
    job: i64,
    blocks: u64,
    flagged_blocks: u64,
    specific_blocks: u64,
    ocr_only_blocks: u64,
    summary: Vec<String>,
    entries: Vec<Entry>,
}

impl Report {
    pub fn text(&self) -> String {
        let mut text = format!("Review notes for job {}\n", self.job);
        if self.summary.is_empty() {
            text.push_str("No findings recorded.");
        } else {
            text.push_str(&self.summary.join("\n"));
            text.push_str(&format!(
                "\n\nFull findings and zero-based passage indices — librarian --json review {}",
                self.job
            ));
        }
        text
    }
}

pub fn report(library: &Library, job: i64) -> Result<Report> {
    // One snapshot even if a separate worker retries a job while it is open.
    let tx = library.db.unchecked_transaction()?;
    let state = library.job(job)?;
    ensure!(
        matches!(state.status.as_str(), "complete" | "needs_review"),
        "Job {job} has no finished edition"
    );
    let mut summary = Summary::default();
    let mut entries = Vec::new();
    let mut count = 0;
    let mut query = tx.prepare(
        "SELECT ordinal, payload, needs_review FROM accepted WHERE job=? ORDER BY ordinal",
    )?;
    let mut rows = query.query([job])?;
    while let Some(row) = rows.next()? {
        let ordinal = u64::try_from(row.get::<_, i64>(0)?)?;
        ensure!(count == ordinal, "Missing accepted block {count}");
        let block: Segment = serde_json::from_str(row.get_ref(1)?.as_str()?)
            .context("Cannot read accepted block")?;
        ensure!(
            row.get::<_, bool>(2)? != block.findings.is_empty(),
            "Inconsistent review status at block {ordinal}"
        );
        summary.record(&block, ordinal, Some(&mut entries));
        count += 1;
    }
    let planned = u64::try_from(tx.query_row(
        "SELECT count(*) FROM planned WHERE job=?",
        [job],
        |r| r.get::<_, i64>(0),
    )?)?;
    ensure!(
        count > 0 && planned == count,
        "Incomplete accepted edition ({count}/{planned})"
    );
    Ok(Report {
        schema: "librarian-review-v1",
        job,
        blocks: count,
        flagged_blocks: summary.flagged,
        specific_blocks: summary.specific,
        ocr_only_blocks: summary.flagged - summary.specific,
        summary: summary.lines(),
        entries,
    })
}
