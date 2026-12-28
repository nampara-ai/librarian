//! The editor. A document is held as numbered lines on a scratch pad. A model
//! reads the pad and answers with edit commands; the harness applies them.
//! Nothing here calls a model: this module holds the pad, the cutting of the
//! document into sections by its structure, the commands and their exact
//! effect, the hints a check round is given, and the card that orients every
//! request. The text a model does not touch is never retyped.
use crate::corpus::{Content, Segment, render_content};
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "editor-v2";
pub const SURVEY: &str = include_str!("../prompts/editor-survey-v1.txt");
pub const BRIEF: &str = include_str!("../prompts/editor-brief-v1.txt");
pub const EDIT_V1: &str = include_str!("../prompts/editor-edit-v1.txt");
pub const EDIT: &str = include_str!("../prompts/editor-edit-v2.txt");
pub const CHECK_V1: &str = include_str!("../prompts/editor-check-v1.txt");
pub const CHECK: &str = include_str!("../prompts/editor-check-v2.txt");

/// Words on one pad line. A longer paragraph is spread over several lines that
/// continue one another, so that a command can name a short line.
const LINE_WORDS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// Prose. `joined` lines continue the paragraph of the line before.
    Text,
    Heading {
        level: u8,
    },
    /// A list item or quotation line; the prefix (`- `, `1. `, `> `) is kept.
    Item {
        prefix: String,
    },
    /// Tables, code, equations, figures, picture marks: shown, never edited.
    Locked {
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// Permanent number. A line made by `split` gets the next free number.
    pub id: u32,
    /// Original pad line IDs carried into a merged or split line. On an
    /// untouched line its own ID supplies the provenance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_lines: Vec<u32>,
    pub kind: Kind,
    pub text: String,
    #[serde(default)]
    pub joined: bool,
    #[serde(default)]
    pub deleted: bool,
    /// The line whose range command took this line's text in, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<u32>,
}

impl Line {
    pub fn original_lines(&self) -> impl Iterator<Item = u32> + '_ {
        self.source_lines
            .iter()
            .copied()
            .chain(self.source_lines.is_empty().then_some(self.id))
    }

    fn include_lines(&mut self, other: &Self) {
        if self.source_lines.is_empty() {
            self.source_lines.push(self.id);
        }
        self.source_lines.extend(other.original_lines());
        self.source_lines.sort_unstable();
        self.source_lines.dedup();
    }

    fn words(&self) -> usize {
        if matches!(self.kind, Kind::Locked { .. }) {
            0
        } else {
            self.text.split_whitespace().count()
        }
    }
}

/// Mechanical repairs that need no judgment.
pub fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for ch in text.chars() {
        let replaced: &str = match ch {
            '\u{ad}' | '\u{200b}' | '\u{feff}' => continue,
            '\u{fb00}' => "ff",
            '\u{fb01}' => "fi",
            '\u{fb02}' => "fl",
            '\u{fb03}' => "ffi",
            '\u{fb04}' => "ffl",
            '\u{a0}' | '\t' | '\n' | '\r' => " ",
            _ => "",
        };
        if ch == ' ' || replaced == " " {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        if replaced.is_empty() {
            out.push(ch);
        } else {
            out.push_str(replaced);
        }
    }
    out
}

/// Spread a paragraph over lines of about [`LINE_WORDS`] words, cutting after
/// a sentence where one ends near the limit.
fn spread(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    let mut lines = Vec::new();
    let mut start = 0;
    while start < words.len() {
        let mut end = (start + LINE_WORDS).min(words.len());
        if end < words.len() {
            let floor = start + LINE_WORDS * 2 / 3;
            if let Some(cut) = (floor..end)
                .rev()
                .find(|&k| words[k - 1].ends_with(['.', '!', '?', '"', '\u{201d}']))
            {
                end = cut;
            }
        }
        lines.push(words[start..end].join(" "));
        start = end;
    }
    lines
}

fn list_prefix(line: &str) -> Option<(String, &str)> {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    let marker = if ["- ", "* ", "+ ", "> "].iter().any(|m| rest.starts_with(m)) {
        2
    } else {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits > 0
            && digits < 10
            && rest[digits..].starts_with(['.', ')'])
            && rest[digits + 1..].starts_with(' ')
        {
            digits + 2
        } else {
            return None;
        }
    };
    Some((line[..indent + marker].to_owned(), &line[indent + marker..]))
}

/// Subtitle cue numbers and time codes. They are scaffolding, not text.
fn cue_label(segment: &Segment) -> bool {
    segment.id.starts_with("cue-")
        && segment.id.contains("-time:")
        && matches!(segment.content, Content::Markdown { .. })
}

fn locked_label(text: &str) -> String {
    let first = text.trim_start();
    if first.starts_with("<!--") {
        "picture".into()
    } else if first.starts_with('|') || first.starts_with("<table") {
        "table".into()
    } else if first.starts_with("```") || first.starts_with("~~~") {
        "code".into()
    } else if first.starts_with("$$") {
        "equation".into()
    } else {
        "layout".into()
    }
}

/// The pad of a document: its extracted blocks as numbered lines.
pub fn pad(blocks: &[Segment]) -> Result<Vec<Line>, String> {
    Ok(pad_with_sources(blocks)?.lines)
}

/// Each entry gives the input block index and the half-open range of pad lines
/// it supplied. A line of joined speech can contain words from several cues.
pub struct SourcePad {
    pub lines: Vec<Line>,
    pub sources: Vec<(usize, std::ops::Range<usize>)>,
}

pub fn pad_with_sources(blocks: &[Segment]) -> Result<SourcePad, String> {
    let mut sources = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let push = |kind: Kind, text: String, joined: bool, lines: &mut Vec<Line>| {
        let id = lines.len() as u32 + 1;
        lines.push(Line {
            id,
            source_lines: Vec::new(),
            kind,
            text,
            joined,
            deleted: false,
            merged: None,
        });
    };
    let prose = |text: &str, joined: bool, lines: &mut Vec<Line>| {
        for (n, part) in spread(&tidy(text)).into_iter().enumerate() {
            push(Kind::Text, part, joined || n > 0, lines);
        }
    };
    // The cues of a subtitle file are pieces of one flow of speech. They are
    // gathered into one paragraph, so that the model sees sentences and not
    // fragments; it breaks the paragraphs where the speech turns.
    let mut speech = String::new();
    // A cue contributes exactly this many tidied words to the speech flow.
    let mut cues = Vec::<(usize, usize)>::new();
    let flush_speech = |speech: &mut String,
                        cues: &mut Vec<(usize, usize)>,
                        lines: &mut Vec<Line>,
                        sources: &mut Vec<(usize, std::ops::Range<usize>)>| {
        let mut line = lines.len();
        prose(speech, false, lines);
        let mut consumed = 0;
        for (block, mut words) in cues.drain(..) {
            let start = line;
            while words > 0 {
                let count = lines[line].text.split(' ').count();
                let take = words.min(count - consumed);
                words -= take;
                consumed += take;
                if consumed == count {
                    line += 1;
                    consumed = 0;
                }
            }
            sources.push((block, start..line + usize::from(consumed > 0)));
        }
        speech.clear();
    };
    for (block_index, block) in blocks.iter().enumerate() {
        if cue_label(block) {
            continue;
        }
        let cue = block.id.starts_with("cue-") && matches!(block.content, Content::Prose { .. });
        if cue {
            let words = tidy(block.content.editable_text().unwrap_or_default());
            if !words.is_empty() {
                cues.push((block_index, words.split(' ').count()));
                speech.push(' ');
                speech.push_str(&words);
            }
            continue;
        }
        if !cues.is_empty() {
            flush_speech(&mut speech, &mut cues, &mut lines, &mut sources);
        }
        let start = lines.len();
        match &block.content {
            Content::Prose { text } => prose(text, block.continuation, &mut lines),
            Content::Heading { level, text } => {
                push(
                    Kind::Heading { level: *level },
                    tidy(text),
                    false,
                    &mut lines,
                );
            }
            Content::ListItem { .. } => {
                let rendered = render_content(&block.content)?;
                if let Some((prefix, rest)) = list_prefix(&rendered) {
                    push(Kind::Item { prefix }, tidy(rest), false, &mut lines);
                } else {
                    prose(&rendered, false, &mut lines);
                }
            }
            Content::MarkdownProse { text } => {
                let mut paragraph = String::new();
                let flush = |paragraph: &mut String, lines: &mut Vec<Line>| {
                    if !paragraph.trim().is_empty() {
                        prose(
                            paragraph,
                            block.continuation && lines_empty_or(lines),
                            lines,
                        );
                    }
                    paragraph.clear();
                };
                for raw in text.lines() {
                    let trimmed = raw.trim_start();
                    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
                    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
                        flush(&mut paragraph, &mut lines);
                        push(
                            Kind::Heading {
                                level: hashes as u8,
                            },
                            tidy(&trimmed[hashes + 1..]),
                            false,
                            &mut lines,
                        );
                    } else if let Some((prefix, rest)) = list_prefix(raw) {
                        flush(&mut paragraph, &mut lines);
                        push(Kind::Item { prefix }, tidy(rest), false, &mut lines);
                    } else if raw.trim().is_empty() {
                        flush(&mut paragraph, &mut lines);
                    } else {
                        paragraph.push(' ');
                        paragraph.push_str(raw);
                    }
                }
                flush(&mut paragraph, &mut lines);
            }
            other => {
                let text = render_content(other)?;
                if text.trim().is_empty() {
                    continue;
                }
                let label = locked_label(&text);
                push(
                    Kind::Locked { label },
                    text.trim_end().to_owned(),
                    false,
                    &mut lines,
                );
            }
        }
        if start < lines.len() {
            sources.push((block_index, start..lines.len()));
        }
    }
    flush_speech(&mut speech, &mut cues, &mut lines, &mut sources);
    Ok(SourcePad { lines, sources })
}

// A continued block joins the paragraph before it only when one exists.
fn lines_empty_or(lines: &[Line]) -> bool {
    lines.last().is_some_and(|l| matches!(l.kind, Kind::Text))
}

/// The pad as Markdown. A pad that no command has touched renders the
/// extracted text, with white space made regular.
pub fn render(lines: &[Line]) -> String {
    render_with_sources(lines, |_, _| {})
}

/// Report each surviving line's byte interval in the same Markdown returned
/// to the publisher. Leading separators belong to the following line.
pub fn render_with_sources(
    lines: &[Line],
    mut record: impl FnMut(&Line, std::ops::Range<usize>),
) -> String {
    let mut out = String::new();
    let mut previous: Option<&Line> = None;
    for line in lines.iter().filter(|l| !l.deleted) {
        let start = out.len();
        if let Some(before) = previous {
            let continues =
                line.joined && matches!(line.kind, Kind::Text) && matches!(before.kind, Kind::Text);
            let in_list =
                matches!(line.kind, Kind::Item { .. }) && matches!(before.kind, Kind::Item { .. });
            out.push_str(if continues {
                " "
            } else if in_list {
                "\n"
            } else {
                "\n\n"
            });
        }
        match &line.kind {
            Kind::Text | Kind::Locked { .. } => out.push_str(&line.text),
            Kind::Heading { level } => {
                out.push_str(&"#".repeat((*level).clamp(1, 6) as usize));
                out.push(' ');
                out.push_str(&line.text);
            }
            Kind::Item { prefix } => {
                out.push_str(prefix);
                out.push_str(&line.text);
            }
        }
        record(line, start..out.len());
        previous = Some(line);
    }
    out
}

/// A run of pad lines edited together, with its place in the outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// Index of the first line and one past the last.
    pub start: usize,
    pub end: usize,
    /// The headings above this section, outermost first.
    pub path: Vec<String>,
    pub words: usize,
}

/// Cut a pad into sections of about `target` words along its structure: at
/// the highest headings first, then at lower headings, and only when a part
/// has no headings left, at paragraph starts. Sections smaller than half the
/// target are merged with a neighbour while the two stay within the target.
pub fn sections(lines: &[Line], target: usize) -> Vec<Section> {
    let target = target.max(200);
    let words: Vec<usize> = lines.iter().map(Line::words).collect();
    let total = |a: usize, b: usize| words[a..b].iter().sum::<usize>();
    fn cut(
        lines: &[Line],
        words: &dyn Fn(usize, usize) -> usize,
        start: usize,
        end: usize,
        target: usize,
        out: &mut Vec<(usize, usize)>,
    ) {
        if start >= end {
            return;
        }
        if words(start, end) <= target {
            out.push((start, end));
            return;
        }
        // The highest heading level inside the part, past its first line.
        let level = lines[start + 1..end]
            .iter()
            .filter_map(|l| match l.kind {
                Kind::Heading { level } => Some(level),
                _ => None,
            })
            .min();
        if let Some(level) = level {
            let mut at = start;
            for i in start + 1..end {
                if matches!(lines[i].kind, Kind::Heading { level: l } if l <= level) {
                    cut(lines, words, at, i, target, out);
                    at = i;
                }
            }
            if at > start {
                cut(lines, words, at, end, target, out);
                return;
            }
        }
        // No heading to cut at: cut at paragraph starts near equal shares,
        // and inside a paragraph only when it alone exceeds the target.
        let parts = words(start, end).div_ceil(target).max(2);
        let share = words(start, end) / parts;
        let mut at = start;
        let mut size = 0;
        for (i, line) in lines.iter().enumerate().take(end).skip(start) {
            let starts = !line.joined;
            if i > at && size >= share && (starts || size >= target) {
                out.push((at, i));
                at = i;
                size = 0;
            }
            size += words(i, i + 1);
        }
        out.push((at, end));
    }
    let mut ranges = Vec::new();
    cut(lines, &total, 0, lines.len(), target, &mut ranges);
    // Merge small neighbours unless the second range opens a heading at least as
    // high as the first range's opening heading (crossing into a new parent/article).
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in ranges {
        if let Some(last) = merged.last_mut()
            && (total(last.0, last.1) < target / 2 || total(a, b) < target / 2)
            && total(last.0, b) <= target
        {
            let crosses_major = match (&lines[last.0].kind, &lines[a].kind) {
                (Kind::Heading { level: l1 }, Kind::Heading { level: l2 }) => *l2 <= *l1,
                (_, Kind::Heading { level: l2 }) => *l2 <= 2,
                _ => false,
            };
            if !crosses_major {
                last.1 = b;
                continue;
            }
        }
        merged.push((a, b));
    }
    // Headings above each section.
    let mut result = Vec::new();
    let mut outline: Vec<(u8, String)> = Vec::new();
    let mut cursor = 0;
    for (a, b) in merged {
        while cursor < a {
            if !lines[cursor].deleted
                && let Kind::Heading { level } = lines[cursor].kind
            {
                outline.retain(|(l, _)| *l < level);
                outline.push((level, lines[cursor].text.clone()));
            }
            cursor += 1;
        }
        let mut path: Vec<String> = outline.iter().map(|(_, t)| t.clone()).collect();
        if !lines[a].deleted
            && let Kind::Heading { level } = lines[a].kind
        {
            let keep = outline.iter().filter(|(l, _)| *l < level).count();
            path.truncate(keep);
            path.push(lines[a].text.clone());
        }
        result.push(Section {
            start: a,
            end: b,
            path,
            words: total(a, b),
        });
    }
    result
}

/// Governing heading path (outermost first) at pad index `at`, skipping deleted lines.
/// Safe to recompute after manual edits, `heading` ops, or `split`.
pub fn path_at(lines: &[Line], at: usize) -> Vec<String> {
    let mut outline: Vec<(u8, String)> = Vec::new();
    for line in lines.iter().take(at.min(lines.len())) {
        if line.deleted {
            continue;
        }
        if let Kind::Heading { level } = line.kind {
            outline.retain(|(l, _)| *l < level);
            outline.push((level, line.text.clone()));
        }
    }
    if let Some(line) = lines.get(at)
        && !line.deleted
        && let Kind::Heading { level } = line.kind
    {
        outline.retain(|(l, _)| *l < level);
        outline.push((level, line.text.clone()));
    }
    outline.into_iter().map(|(_, t)| t).collect()
}

/// One edit command. Unused fields are empty or zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Op {
    /// replace, set, delete, restore, split, join, break, heading.
    pub op: String,
    pub line: u32,
    #[serde(default)]
    pub find: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub level: u8,
    /// For set: the last line of a range rewritten as one text. Zero for one line.
    #[serde(default)]
    pub to: u32,
}

/// The JSON schema of a reply: commands, whether the section is finished, and
/// a short note. A strict schema, for providers that enforce one, names every
/// field as required; otherwise only what a reply cannot do without.
pub fn reply_schema(strict: bool) -> serde_json::Value {
    let string = serde_json::json!({"type": "string"});
    let op = serde_json::json!({
        "type": "object",
        "properties": {
            "op": {"type": "string", "enum": ["replace", "set", "delete", "restore", "split", "join", "break", "heading"]},
            "line": {"type": "integer"},
            "find": string,
            "text": string,
            "level": {"type": "integer"},
            "to": {"type": "integer"}
        },
        "required": if strict { serde_json::json!(["op", "line", "find", "text", "level", "to"]) } else { serde_json::json!(["op", "line"]) },
        "additionalProperties": false
    });
    serde_json::json!({
        "type": "object",
        "properties": {
            "ops": {"type": "array", "items": op},
            "done": {"type": "boolean"},
            "note": string
        },
        "required": if strict { serde_json::json!(["ops", "done", "note"]) } else { serde_json::json!(["ops"]) },
        "additionalProperties": false
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub ops: Vec<Op>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub note: String,
}

/// What became of one command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub op: Op,
    /// Empty when the command was applied; otherwise why it was not.
    pub failed: String,
}

/// Apply commands to the lines of one section, in order. `allowed` holds the
/// ids a command may name. A command that cannot be applied is reported and
/// changes nothing.
pub fn apply(
    lines: &mut Vec<Line>,
    original: &[Line],
    allowed: &mut Vec<u32>,
    next_id: &mut u32,
    ops: &[Op],
) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    for op in ops {
        let failed = apply_one(lines, original, allowed, next_id, op).err();
        outcomes.push(Outcome {
            op: op.clone(),
            failed: failed.unwrap_or_default(),
        });
    }
    seams(lines, original, allowed);
    outcomes
}

fn apply_one(
    lines: &mut Vec<Line>,
    original: &[Line],
    allowed: &mut Vec<u32>,
    next_id: &mut u32,
    op: &Op,
) -> Result<(), String> {
    if !allowed.contains(&op.line) {
        return Err(format!("line {} is not in this section", op.line));
    }
    let at = lines
        .iter()
        .position(|l| l.id == op.line)
        .ok_or_else(|| format!("line {} does not exist", op.line))?;
    if matches!(lines[at].kind, Kind::Locked { .. }) {
        return Err(format!("line {} is locked and cannot be edited", op.line));
    }
    if lines[at].deleted && op.op == "delete" {
        return Ok(());
    }
    if lines[at].deleted && op.op != "restore" {
        return Err(format!("line {} is deleted; restore it first", op.line));
    }
    // A model sometimes copies the pad's own marks into its text: the line
    // number, or the marker that shows the line's kind. They are not text.
    let mut text = op.text.trim();
    if let Some(rest) = text.strip_prefix(&format!("{} ", op.line)) {
        text = rest.trim_start();
    }
    if let Some(rest) = text.strip_prefix(&format!("{} ", marker(&lines[at]))) {
        text = rest.trim_start();
    }
    let kind = if op.op == "replace" && op.find.is_empty() && !text.is_empty() {
        // Nothing to find: the whole line is meant.
        "set"
    } else {
        op.op.as_str()
    };
    match kind {
        "replace" => {
            let find = op.find.as_str();
            if find.is_empty() {
                return Err("replace needs the exact text to find".into());
            }
            let count = lines[at].text.matches(find).count();
            match count {
                // The repair is already there: an earlier round made it.
                0 if !text.is_empty() && lines[at].text.contains(text) => return Ok(()),
                0 => {
                    return Err(format!(
                        "\"{find}\" is not in line {}, which now reads: \"{}\"",
                        op.line, lines[at].text
                    ));
                }
                1 => {}
                n => {
                    return Err(format!(
                        "\"{find}\" occurs {n} times in line {}; quote more of it. The line reads: \"{}\"",
                        op.line, lines[at].text
                    ));
                }
            }
            let line = lines[at].text.clone();
            let position = line.find(find).unwrap_or(0);
            let before = &line[..position];
            let after = &line[position + find.len()..];
            // A replacement that already carries the words on either side of
            // the found text rewrites the line through to that side: carried
            // out literally, it would repeat them.
            let carries = |side: &str| {
                let side = norm_words(side);
                side.len() >= 3 && common(&norm_words(text), &side) * 10 >= side.len() * 7
            };
            let ends_with_after = shares_edge(text, after, true) || carries(after);
            let starts_with_before = shares_edge(text, before, false) || carries(before);
            lines[at].text = tidy(&format!(
                "{}{}{}",
                if starts_with_before { "" } else { before },
                text,
                if ends_with_after { "" } else { after }
            ));
        }
        "set" => {
            if text.is_empty() {
                return Err("set needs the new text; use delete to remove a line".into());
            }
            // A range: the lines from this one to `to` become this one line.
            let mut last = at;
            if op.to != 0 && op.to != op.line {
                last = lines
                    .iter()
                    .position(|l| l.id == op.to)
                    .filter(|&end| end > at)
                    .ok_or_else(|| {
                        format!("line {} does not follow line {} on the pad", op.to, op.line)
                    })?;
                if let Some(bad) = lines[at + 1..=last]
                    .iter()
                    .find(|l| !allowed.contains(&l.id) || matches!(l.kind, Kind::Locked { .. }))
                {
                    return Err(format!(
                        "the range reaches line {}, which cannot be edited",
                        bad.id
                    ));
                }
            }
            lines[at].text = tidy(text);
            let (head, tail) = lines.split_at_mut(at + 1);
            for line in &mut tail[..last - at] {
                if !line.deleted {
                    head[at].include_lines(line);
                    line.deleted = true;
                    line.merged = Some(op.line);
                }
            }
            if last > at {
                return Ok(());
            }
        }
        "delete" => lines[at].deleted = true,
        "restore" => {
            let first = original.iter().find(|l| l.id == op.line).ok_or_else(|| {
                format!("line {} was made by a split and has no original", op.line)
            })?;
            lines[at].text = first.text.clone();
            lines[at].kind = first.kind.clone();
            lines[at].joined = first.joined;
            lines[at].deleted = false;
            lines[at].merged = None;
            lines[at].source_lines.clone_from(&first.source_lines);
        }
        "split" => {
            let find = op.find.as_str();
            let Some(cut) = (!find.is_empty())
                .then(|| lines[at].text.find(find))
                .flatten()
                .filter(|&c| c > 0)
            else {
                return Err(format!(
                    "split needs text from inside line {} at which the new paragraph begins",
                    op.line
                ));
            };
            let rest = lines[at].text[cut..].trim().to_owned();
            lines[at].text = lines[at].text[..cut].trim_end().to_owned();
            let id = *next_id;
            *next_id += 1;
            allowed.push(id);
            let source_lines = lines[at].original_lines().collect();
            lines.insert(
                at + 1,
                Line {
                    id,
                    source_lines,
                    kind: Kind::Text,
                    text: rest,
                    joined: false,
                    deleted: false,
                    merged: None,
                },
            );
            // The lines that continued the first part now continue the second.
        }
        "join" => {
            lines[at].joined = true;
            return Ok(());
        }
        "break" => lines[at].joined = false,
        "heading" => {
            lines[at].kind = if op.level == 0 {
                Kind::Text
            } else {
                Kind::Heading {
                    level: op.level.min(6),
                }
            };
            lines[at].joined = false;
        }
        other => return Err(format!("unknown command \"{other}\"")),
    }
    if matches!(kind, "set" | "replace") {
        absorb(lines, allowed, at);
    }
    Ok(())
}

/// A line that grew to carry the text of the lines after it was rewritten
/// together with them: the model put a range into one command. The lines it
/// absorbed are deleted, so that their text does not stand twice. A line is
/// absorbed when the grown line ends with its last three words.
fn absorb(lines: &mut [Line], allowed: &[u32], at: usize) {
    let grown = lines[at].text.split_whitespace().count();
    // Ordinary repairs move a few words across a line's edge; only a line that
    // grew well past a pad line's length carried the lines after it.
    if grown < LINE_WORDS * 3 / 2 {
        return;
    }
    let mut covered = 0;
    let mut last = None;
    for (offset, line) in lines[at + 1..].iter().enumerate() {
        if !allowed.contains(&line.id) || matches!(line.kind, Kind::Locked { .. }) {
            break;
        }
        if line.deleted {
            continue;
        }
        covered += line.text.split_whitespace().count();
        if covered > grown {
            break;
        }
        if shares_edge(&lines[at].text, &line.text, true) {
            last = Some(at + 1 + offset);
        }
    }
    if let Some(last) = last {
        let id = lines[at].id;
        let (head, tail) = lines.split_at_mut(at + 1);
        for line in &mut tail[..last - at] {
            if !line.deleted {
                head[at].include_lines(line);
            }
            line.deleted = true;
            line.merged = Some(id);
        }
    }
}

/// Whether `text` ends (or begins) with the last (or first) three words of
/// `side`, compared without case or punctuation.
fn norm_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// Length of the longest common subsequence of two word lists.
fn common(a: &[String], b: &[String]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y {
                diagonal + 1
            } else {
                above.max(row[j])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

/// How many words at the start of `next` repeat the end of `line`: the
/// longest overlap of at least six words that matches in nine words of ten.
fn overlap(line: &str, next: &str) -> usize {
    let (a, b) = (norm_words(line), norm_words(next));
    let most = a.len().min(b.len()).min(150);
    (6..=most)
        .rev()
        .find(|&k| common(&a[a.len() - k..], &b[..k]) * 10 >= k * 9)
        .unwrap_or(0)
}

/// Remove text that a round made stand twice across a line break: where a
/// line now ends with the words the next line begins with. An overlap that
/// the original pad already had is the author's and stays.
fn seams(lines: &mut [Line], original: &[Line], allowed: &[u32]) {
    let live: Vec<usize> = (0..lines.len())
        .filter(|&i| {
            !lines[i].deleted
                && matches!(lines[i].kind, Kind::Text)
                && allowed.contains(&lines[i].id)
        })
        .collect();
    for pair in live.windows(2) {
        let (i, j) = (pair[0], pair[1]);
        let k = overlap(&lines[i].text, &lines[j].text);
        if k == 0 {
            continue;
        }
        let was = |id: u32| {
            original
                .iter()
                .find(|l| l.id == id)
                .map(|l| l.text.as_str())
        };
        if let (Some(a), Some(b)) = (was(lines[i].id), was(lines[j].id))
            && overlap(a, b) > 0
        {
            continue;
        }
        // Drop the words of the next line up to its k-th word that has a
        // letter or a digit.
        let mut seen = 0;
        let mut cut = lines[j].text.len();
        let mut offset = 0;
        for word in lines[j].text.split(' ') {
            offset += word.len() + 1;
            if word.chars().any(char::is_alphanumeric) {
                seen += 1;
            }
            if seen == k {
                cut = offset.min(lines[j].text.len());
                break;
            }
        }
        let (before, after) = lines.split_at_mut(j);
        before[i].include_lines(&after[0]);
        let rest = lines[j].text[cut..].trim().to_owned();
        if rest.chars().any(char::is_alphanumeric) {
            lines[j].text = rest;
        } else {
            lines[j].deleted = true;
            lines[j].merged = Some(lines[i].id);
        }
    }
}

fn shares_edge(text: &str, side: &str, end: bool) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (t, s) = (words(text), words(side));
    if t.len() < 3 || s.len() < 3 {
        return false;
    }
    if end {
        t[t.len() - 3..] == s[s.len() - 3..]
    } else {
        t[..3] == s[..3]
    }
}

fn marker(line: &Line) -> String {
    match &line.kind {
        Kind::Text if line.joined => "+".into(),
        Kind::Text => "¶".into(),
        Kind::Heading { level } => format!("H{level}"),
        Kind::Item { prefix } => format!("•{}", prefix.trim()),
        Kind::Locked { label } => format!("[{label}]"),
    }
}

/// The pad as the model reads it: one line per row, with its number and
/// marker. Locked lines are shown short.
pub fn show(lines: &[Line]) -> String {
    let mut out = String::new();
    for line in lines {
        let text = match &line.kind {
            Kind::Locked { .. } => {
                let mut short: String = line.text.chars().take(80).collect();
                short = short.replace('\n', " ");
                format!("{short}… (locked)")
            }
            _ => line.text.clone(),
        };
        if let Some(into) = line.merged.filter(|_| line.deleted) {
            out.push_str(&format!("{} (merged into {into})\n", line.id));
        } else if line.deleted {
            out.push_str(&format!("{} (deleted) {}\n", line.id, text));
        } else {
            out.push_str(&format!("{} {} {}\n", line.id, marker(line), text));
        }
    }
    out
}

/// What a check round is told about one changed line.
fn hint(before: Option<&Line>, after: &Line) -> Option<String> {
    let was = before.map(|l| l.text.as_str()).unwrap_or_default();
    if let Some(into) = after.merged.filter(|_| after.deleted) {
        return Some(format!(
            "{}: merged into line {into} by a range command",
            after.id
        ));
    }
    if after.deleted {
        return Some(format!("{}: deleted. It read: \"{}\"", after.id, was));
    }
    if before.is_none() {
        return Some(format!("{}: new line made by a split", after.id));
    }
    let before = before.unwrap();
    let mut notes = Vec::new();
    if before.kind != after.kind {
        notes.push(format!("now {}", marker(after)));
    }
    if before.joined != after.joined {
        notes.push(
            if after.joined {
                "now joined to the line before"
            } else {
                "now begins a paragraph"
            }
            .into(),
        );
    }
    if before.text != after.text {
        let ledger = crate::clean::account(&before.text, &after.text);
        let mut words = Vec::new();
        for change in &ledger.changes {
            match change.kind.as_str() {
                "removed" => words.push(format!("removed \"{}\"", change.before)),
                "inserted" => words.push(format!("added \"{}\"", change.after)),
                _ => words.push(format!("\"{}\" became \"{}\"", change.before, change.after)),
            }
        }
        let debris = ledger.fillers_removed + ledger.repeats_removed;
        if debris > 0 {
            words.push(format!("{debris} filler or repeated words removed"));
        }
        if !ledger.numbers_lost.is_empty() || !ledger.numbers_added.is_empty() {
            words.push(format!(
                "numbers changed (lost: {}; added: {})",
                ledger.numbers_lost.join(", "),
                ledger.numbers_added.join(", ")
            ));
        }
        if ledger.longest_removed >= 6 {
            words.push(format!(
                "{} words removed in one run",
                ledger.longest_removed
            ));
        }
        if words.is_empty() {
            words.push("punctuation or capitals only".into());
        }
        notes.push(words.join("; "));
    }
    (!notes.is_empty()).then(|| format!("{}: {}", after.id, notes.join(". ")))
}

/// The changes of a section since its original, one hint per changed line.
pub fn hints(original: &[Line], current: &[Line]) -> Vec<String> {
    current
        .iter()
        .filter_map(|line| {
            let before = original.iter().find(|o| o.id == line.id);
            if before == Some(line) {
                None
            } else {
                hint(before, line)
            }
        })
        .collect()
}

/// What a whole document is about, as the survey found it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brief {
    pub summary: String,
    pub voice: String,
    /// Correct spellings, each with the wrong forms seen.
    pub terms: Vec<Term>,
    /// Recurring machine errors, such as "rn" read as "m".
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Term {
    pub term: String,
    #[serde(default)]
    pub variants: Vec<String>,
}

pub fn brief_schema(strict: bool) -> serde_json::Value {
    let string = serde_json::json!({"type": "string"});
    let strings = serde_json::json!({"type": "array", "items": string});
    serde_json::json!({
        "type": "object",
        "properties": {
            "summary": string,
            "voice": string,
            "terms": {"type": "array", "items": {
                "type": "object",
                "properties": {"term": string, "variants": strings},
                "required": if strict { serde_json::json!(["term", "variants"]) } else { serde_json::json!(["term"]) },
                "additionalProperties": false
            }},
            "patterns": strings
        },
        "required": if strict { serde_json::json!(["summary", "voice", "terms", "patterns"]) } else { serde_json::json!([]) },
        "additionalProperties": false
    })
}

/// Where a request stands: everything a model needs to orient itself, in a
/// few lines, rendered from the ledger.
pub struct Card<'a> {
    pub document: &'a str,
    pub position: (usize, usize),
    pub path: &'a [String],
    pub brief: Option<&'a Brief>,
    pub house_style: &'a str,
    pub glossary: &'a [(String, String)],
    pub before: &'a str,
    pub after: &'a str,
    pub round: usize,
    pub rounds: usize,
}

impl Card<'_> {
    pub fn render(&self) -> String {
        let mut out = format!(
            "DOCUMENT  {}\nSECTION   {} of {}{}\nROUND     {} of {}\n",
            self.document,
            self.position.0,
            self.position.1,
            if self.path.is_empty() {
                String::new()
            } else {
                format!(" · {}", self.path.join(" › "))
            },
            self.round,
            self.rounds
        );
        if let Some(brief) = self.brief {
            if !brief.summary.is_empty() {
                out.push_str(&format!("ABOUT     {}\n", brief.summary));
            }
            if !brief.voice.is_empty() {
                out.push_str(&format!("VOICE     {}\n", brief.voice));
            }
            let terms: Vec<String> = brief
                .terms
                .iter()
                .take(40)
                .map(|t| {
                    if t.variants.is_empty() {
                        t.term.clone()
                    } else {
                        format!("{} (not {})", t.term, t.variants.join(", "))
                    }
                })
                .collect();
            if !terms.is_empty() {
                out.push_str(&format!("SPELLINGS {}\n", terms.join("; ")));
            }
            if !brief.patterns.is_empty() {
                out.push_str(&format!(
                    "ERRORS    {}\n",
                    brief
                        .patterns
                        .iter()
                        .take(12)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            }
        }
        if !self.glossary.is_empty() {
            let terms: Vec<String> = self
                .glossary
                .iter()
                .map(|(t, n)| {
                    if n.is_empty() {
                        t.clone()
                    } else {
                        format!("{t} ({n})")
                    }
                })
                .collect();
            out.push_str(&format!("OWNER     {}\n", terms.join("; ")));
        }
        if !self.house_style.trim().is_empty() {
            out.push_str(&format!("STYLE     {}\n", self.house_style.trim()));
        }
        if !self.before.trim().is_empty() {
            out.push_str(&format!("BEFORE    …{}\n", self.before.trim()));
        }
        if !self.after.trim().is_empty() {
            out.push_str(&format!("AFTER     {}…\n", self.after.trim()));
        }
        out
    }
}

/// The last or first `words` words of some lines, for the card.
pub fn edge(lines: &[Line], words: usize, tail: bool) -> String {
    let text = render(lines);
    let all: Vec<&str> = text.split_whitespace().collect();
    if tail {
        all[all.len().saturating_sub(words)..].join(" ")
    } else {
        all[..all.len().min(words)].join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str) -> Segment {
        Segment {
            id: "b".into(),
            content: Content::MarkdownProse { text: text.into() },
            evidence: vec![],
            findings: vec![],
            continuation: false,
            tight_join: false,
            logical_part: None,
        }
    }

    fn op(op: &str, line: u32, find: &str, text: &str) -> Op {
        Op {
            op: op.into(),
            line,
            find: find.into(),
            text: text.into(),
            level: 0,
            to: 0,
        }
    }

    #[test]
    fn the_pad_round_trips_and_commands_change_only_what_they_name() {
        let source = "# Chapter One\n\nThe govern mint of the united states was was founded in 1787.\n\n- first item\n- second item";
        let mut blocks = vec![
            block("# Chapter One"),
            block("The govern mint of the united states was was founded in 1787."),
        ];
        blocks.push(block("- first item\n- second item"));
        blocks.push(Segment {
            content: Content::Markdown {
                text: "| a | b |\n| - | - |\n| 1 | 2 |".into(),
            },
            ..block("")
        });
        let original = pad(&blocks).unwrap();
        // An untouched pad renders the extracted text.
        assert!(render(&original).starts_with(source));
        let mut lines = original.clone();
        let mut allowed: Vec<u32> = lines.iter().map(|l| l.id).collect();
        let mut next = lines.len() as u32 + 1;
        let outcomes = apply(
            &mut lines,
            &original,
            &mut allowed,
            &mut next,
            &[
                op("replace", 2, "govern mint", "government"),
                op("replace", 2, "united states was was", "United States was"),
                op("replace", 2, "the", "The"), // ambiguous after the first edits? no: "The" is capitalised
                op("set", 5, "", "x"),          // the table is locked
                op("replace", 3, "missing", "y"),
            ],
        );
        assert_eq!(outcomes[0].failed, "");
        assert_eq!(outcomes[1].failed, "");
        assert!(outcomes[3].failed.contains("locked"));
        assert!(outcomes[4].failed.contains("not in line 3"));
        assert_eq!(
            lines[1].text,
            "The government of The United States was founded in 1787."
        );
        // Lines no command named are unchanged, byte for byte.
        assert_eq!(lines[2], original[2]);
        assert_eq!(lines[4], original[4]);
        // Every change is reported to the check round, with what it was.
        let notes = hints(&original, &lines);
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].contains("\"govern mint\" became \"government\""),
            "{notes:?}"
        );
        // Clear intents are carried out: marks copied from the pad are
        // stripped, a replace with nothing to find sets the line, and a
        // second delete of a line is no fault.
        let mut copy = lines.clone();
        let outcomes = apply(
            &mut copy,
            &original,
            &mut allowed.clone(),
            &mut next.clone(),
            &[
                op("replace", 2, "", "2 ¶ A new line."),
                op("delete", 4, "", ""),
                op("delete", 4, "", ""),
            ],
        );
        assert!(outcomes.iter().all(|o| o.failed.is_empty()), "{outcomes:?}");
        assert_eq!(copy[1].text, "A new line.");
        // A replace that finds the start of a line but rewrites all of it
        // replaces the whole line rather than repeating its end.
        let mut copy = lines.clone();
        apply(
            &mut copy,
            &original,
            &mut allowed.clone(),
            &mut next.clone(),
            &[op(
                "replace",
                2,
                "The government",
                "The new government of the United States was founded in 1787.",
            )],
        );
        assert_eq!(
            copy[1].text,
            "The new government of the United States was founded in 1787."
        );
        // A set that carries the text of the lines after it takes their place.
        let plain: Vec<Segment> = vec![block(&format!(
            "{} alpha beta gamma. {} delta epsilon zeta.",
            "one ".repeat(60),
            "two ".repeat(60)
        ))];
        let first = pad(&plain).unwrap();
        assert_eq!(first.len(), 3);
        let mut grown = first.clone();
        let whole = render(&first);
        apply(
            &mut grown,
            &first,
            &mut vec![1, 2, 3],
            &mut 10,
            &[op("set", 1, "", &whole)],
        );
        assert_eq!(render(&grown), whole);
        // A range command rewrites several lines as one, and says so.
        let mut ranged = first.clone();
        let outcomes = apply(
            &mut ranged,
            &first,
            &mut vec![1, 2, 3],
            &mut 10,
            &[Op {
                to: 2,
                ..op("set", 1, "", "One sentence now.")
            }],
        );
        assert!(outcomes[0].failed.is_empty(), "{outcomes:?}");
        assert!(ranged[1].deleted && ranged[1].merged == Some(1));
        assert!(
            hints(&first, &ranged)
                .iter()
                .any(|h| h.contains("merged into line 1"))
        );
        // A replace that rewrites the rest of its line, and a line that runs on
        // into the next one, leave no text standing twice.
        let words: Vec<String> = (0..150).map(|n| format!("w{n}")).collect();
        let distinct = pad(&[block(&words.join(" "))]).unwrap();
        let rest_of_first: Vec<&str> = distinct[0].text.split_whitespace().skip(1).collect();
        let head_of_second: Vec<&str> = distinct[1].text.split_whitespace().take(8).collect();
        let rewritten = format!(
            "W0 {} {}",
            rest_of_first.join(" "),
            head_of_second.join(" ")
        );
        let mut drift = distinct.clone();
        let outcomes = apply(
            &mut drift,
            &distinct,
            &mut vec![1, 2, 3],
            &mut 10,
            &[op("replace", 1, "w0 w1 w2", &rewritten)],
        );
        assert!(outcomes[0].failed.is_empty(), "{outcomes:?}");
        assert_eq!(norm_words(&render(&drift)), norm_words(&render(&distinct)));
        // A deleted line can be restored exactly.
        apply(
            &mut lines,
            &original,
            &mut allowed,
            &mut next,
            &[op("delete", 3, "", ""), op("restore", 3, "", "")],
        );
        assert_eq!(lines[2], original[2]);
    }

    #[test]
    fn source_ranges_survive_a_shared_cue_line_then_a_rewrite_and_split() {
        let cues = [("alpha", 45), ("bravo", 30), ("charlie", 80)];
        let blocks: Vec<_> = cues
            .iter()
            .enumerate()
            .map(|(index, (word, n))| Segment {
                id: format!("cue-{index}:0-1"),
                content: Content::Prose {
                    text: format!("{word} ").repeat(*n),
                },
                ..block("")
            })
            .collect();
        let pad = pad_with_sources(&blocks).unwrap();
        assert_eq!(pad.sources, [(0, 0..1), (1, 0..2), (2, 1..3)]);
        let original = pad.lines;
        let mut lines = original.clone();
        let mut allowed = vec![1, 2, 3];
        let mut next = 4;
        let update = vec![
            Op {
                to: 2,
                ..op("set", 1, "", "A repaired sentence. Another thought.")
            },
            op("split", 1, "Another thought", ""),
        ];
        let results = apply(&mut lines, &original, &mut allowed, &mut next, &update);
        assert!(results.iter().all(|r| r.failed.is_empty()));
        let mut spans = Vec::new();
        let markdown = render_with_sources(&lines, |l, bytes| {
            spans.push((l.original_lines().collect::<Vec<_>>(), bytes))
        });
        assert_eq!(spans[0].0, [1, 2]);
        assert_eq!(spans[1].0, [1, 2]);
        assert_eq!(spans[2].0, [3]);
        assert_eq!(markdown[spans[1].1.clone()].trim(), "Another thought.");
    }

    #[test]
    fn sections_follow_the_outline_before_word_counts() {
        let mut blocks = Vec::new();
        for chapter in 1..=3 {
            blocks.push(block(&format!("# Chapter {chapter}")));
            for section in 1..=2 {
                blocks.push(block(&format!("## Part {section}")));
                for _ in 0..5 {
                    blocks.push(block(&"word ".repeat(100)));
                }
            }
        }
        let lines = pad(&blocks).unwrap();
        // About 1,000 words a chapter: one section per chapter.
        let cut = sections(&lines, 1200);
        assert_eq!(cut.len(), 3);
        assert!(
            cut.iter()
                .all(|s| matches!(lines[s.start].kind, Kind::Heading { level: 1 }))
        );
        assert_eq!(cut[1].path, ["Chapter 2"]);
        // A smaller target cuts at the parts, never inside a paragraph.
        let cut = sections(&lines, 600);
        assert_eq!(cut.len(), 6);
        assert!(cut.iter().all(|s| !lines[s.start].joined));
        // A document without headings is cut at paragraph starts.
        let plain: Vec<Segment> = (0..20).map(|_| block(&"word ".repeat(100))).collect();
        let lines = pad(&plain).unwrap();
        let cut = sections(&lines, 500);
        assert_eq!(cut.len(), 4);
        assert_eq!(cut.iter().map(|s| s.words).sum::<usize>(), 2000);
    }

    #[test]
    fn sections_respect_higher_heading_boundaries_and_path_at_tracks_edits() {
        let blocks = vec![
            block("# A. Coverage"),
            block("## 1. Covered Property"),
            block(&"word ".repeat(300)),
            block("## 2. Short Extension"),
            block(&"word ".repeat(30)),
            block("# B. Exclusions"),
            block("## 1. Governmental Action"),
            block(&"word ".repeat(300)),
        ];
        let mut lines = pad(&blocks).unwrap();
        // Even with a small section target, "## 2. Short Extension" must NEVER merge into "# B. Exclusions".
        let cut = sections(&lines, 400);
        let b_idx = lines
            .iter()
            .position(|l| l.text == "B. Exclusions")
            .unwrap();
        assert!(
            cut.iter()
                .any(|s| s.start == b_idx && s.path == ["B. Exclusions"]),
            "higher-level heading B. Exclusions must start its own section with clean path"
        );
        let gov_body = lines.len() - 1;
        assert_eq!(
            path_at(&lines, gov_body),
            ["B. Exclusions", "1. Governmental Action"]
        );

        // Deleting a heading updates path_at immediately.
        let gov_head = lines
            .iter()
            .position(|l| l.text == "1. Governmental Action")
            .unwrap();
        lines[gov_head].deleted = true;
        assert_eq!(path_at(&lines, gov_body), ["B. Exclusions"]);
    }
}
