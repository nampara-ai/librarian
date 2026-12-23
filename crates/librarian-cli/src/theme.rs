//! The look of the terminal interface: one palette and one frame for every
//! screen. A screen draws its content into the area that `frame` returns.
//!
//! Colors are the terminal's own named colors, so that dark and light
//! terminal themes keep their contrast. When the environment variable
//! NO_COLOR is set to a non-empty value, no color is used; meaning is then
//! carried by bold, reverse video and the symbols beside each item.
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
};
use std::sync::{Mutex, OnceLock};

/// No color: NO_COLOR is set to a non-empty value.
pub fn plain() -> bool {
    static PLAIN: OnceLock<bool> = OnceLock::new();
    *PLAIN.get_or_init(|| std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()))
}

fn fg(color: Color) -> Style {
    if plain() {
        Style::default()
    } else {
        Style::default().fg(color)
    }
}

/// The product color: the name, keys, focus.
pub fn accent() -> Style {
    fg(Color::Cyan).add_modifier(Modifier::BOLD)
}
/// Headings and labels that matter.
pub fn strong() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}
/// Secondary text: explanations, paths, counts.
pub fn muted() -> Style {
    if plain() {
        Style::default()
    } else {
        Style::default().add_modifier(Modifier::DIM)
    }
}
/// Frames of panes that do not have the focus.
pub fn border() -> Style {
    fg(Color::DarkGray)
}
/// The frame of the pane that has the focus.
pub fn border_focus() -> Style {
    fg(Color::Cyan)
}
/// The selected row of the focused list.
pub fn selected() -> Style {
    if plain() {
        Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            // Bold ANSI black often becomes bright black on colored rows.
            .remove_modifier(Modifier::BOLD | Modifier::DIM)
    }
}
/// The selected row of a list that does not have the focus.
pub fn selected_idle() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}
pub fn success() -> Style {
    fg(Color::Green).add_modifier(Modifier::BOLD)
}
pub fn warning() -> Style {
    fg(Color::Yellow).add_modifier(Modifier::BOLD)
}
pub fn error() -> Style {
    fg(Color::Red).add_modifier(Modifier::BOLD)
}
/// The guided tour's captions.
pub fn guide() -> Style {
    fg(Color::Magenta).add_modifier(Modifier::BOLD)
}

/// Color and symbol of a job status. The symbol carries the meaning without color.
pub fn status(status: &str) -> (Style, &'static str) {
    match status {
        "running" => (accent(), "▶"),
        "complete" => (success(), "✓"),
        "needs_review" => (warning(), "!"),
        "paused" => (warning(), "‖"),
        "budget_exhausted" => (warning(), "$"),
        "failed" => (error(), "✗"),
        "cancelled" => (muted(), "×"),
        "queued" => (muted(), "…"),
        _ => (muted(), "·"),
    }
}

/// A pane with rounded corners.
pub fn pane(title: &str, focused: bool) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(if focused { border_focus() } else { border() })
        .title(Span::styled(
            format!(" {title} "),
            if focused { accent() } else { strong() },
        ))
}

/// The caption of the guided tour, shown on every screen while the tour runs.
#[derive(Clone, Debug)]
pub struct Caption {
    pub step: usize,
    pub total: usize,
    pub heading: String,
    pub text: String,
}

static GUIDE: Mutex<Option<Caption>> = Mutex::new(None);

/// Show a caption on every screen until it is replaced or cleared.
pub fn guide_set(step: usize, total: usize, heading: &str, text: &str) {
    if let Ok(mut guide) = GUIDE.lock() {
        *guide = Some(Caption {
            step,
            total,
            heading: heading.into(),
            text: text.into(),
        });
    }
}
/// Change only the text of the caption in force.
pub fn guide_text(text: &str) {
    if let Ok(mut guide) = GUIDE.lock()
        && let Some(caption) = guide.as_mut()
    {
        caption.text = text.into();
    }
}
pub fn guide_clear() {
    if let Ok(mut guide) = GUIDE.lock() {
        *guide = None;
    }
}
/// The guided tour is running.
pub fn touring() -> bool {
    GUIDE.lock().map(|g| g.is_some()).unwrap_or(false)
}
fn caption() -> Option<Caption> {
    GUIDE.lock().ok().and_then(|g| g.clone())
}

/// Key hints as styled spans, wrapped to the width. Each hint is a key and
/// what it does.
fn hint_lines(keys: &[(&str, &str)], width: u16) -> Vec<Line<'static>> {
    let mut lines = vec![Line::default()];
    let mut used = 0usize;
    for (key, label) in keys {
        let cells = key.chars().count() + label.chars().count() + 4;
        if used > 0 && used + cells > width as usize {
            lines.push(Line::default());
            used = 0;
        }
        let line = lines.last_mut().unwrap();
        line.spans
            .push(Span::raw(if used == 0 { " " } else { "  " }));
        line.spans.push(Span::styled(key.to_string(), accent()));
        line.spans.push(Span::raw(" "));
        line.spans.push(Span::styled(label.to_string(), muted()));
        used += cells;
    }
    lines
}

/// Rows that `text` needs at `width` when wrapped at word boundaries, as a
/// paragraph with word wrapping draws it.
/// The width of the marker that begins a list line ("1. ", "   2  ", "- ",
/// "• "), including the spaces around it; zero for any other line.
fn marker(line: &str) -> usize {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[spaces..];
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let mark = if digits > 0 {
        let after = &rest[digits..];
        if after.starts_with(". ") || after.starts_with(") ") {
            digits + 1
        } else if after.starts_with("  ") {
            digits
        } else {
            return 0;
        }
    } else if rest.starts_with("- ") || rest.starts_with("• ") {
        rest.chars().next().map_or(0, char::len_utf8)
    } else {
        return 0;
    };
    let gap = rest[mark..].len() - rest[mark..].trim_start_matches(' ').len();
    Span::raw(&line[..spaces + mark + gap]).width()
}

/// Wrap list lines so that their continuation stands under their text, not
/// under the marker. Other lines are left to the paragraph's own wrapping.
pub fn hang(text: &str, width: u16) -> String {
    let width = width.max(1) as usize;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let indent = marker(line);
        if indent == 0 || indent * 2 >= width || Span::raw(line).width() <= width {
            out.push(line.to_owned());
            continue;
        }
        let split = line
            .char_indices()
            .scan(0usize, |cells, (at, ch)| {
                *cells += Span::raw(ch.to_string()).width();
                Some((at + ch.len_utf8(), *cells))
            })
            .find(|(_, cells)| *cells == indent)
            .map_or(0, |(at, _)| at);
        let mut current = line[..split].to_owned();
        let mut used = indent;
        let mut fresh = true;
        for word in line[split..].split(' ').filter(|w| !w.is_empty()) {
            let cells = Span::raw(word).width();
            if !fresh && used + 1 + cells > width {
                out.push(std::mem::take(&mut current));
                current = " ".repeat(indent);
                used = indent;
                fresh = true;
            }
            if !fresh {
                current.push(' ');
                used += 1;
            }
            current.push_str(word);
            used += cells;
            fresh = false;
        }
        out.push(current);
    }
    out.join("\n")
}

pub fn rows(text: &str, width: u16) -> u16 {
    let width = width.max(1) as usize;
    let mut total = 0usize;
    for line in text.lines() {
        let mut rows = 1;
        let mut used = 0usize;
        for word in line.split(' ') {
            let mut cells = Span::raw(word).width();
            let gap = usize::from(used > 0);
            if used + gap + cells <= width {
                used += gap + cells;
                continue;
            }
            // The word starts a new row; a word longer than a row is broken.
            if used > 0 {
                rows += 1;
            }
            while cells > width {
                rows += 1;
                cells -= width;
            }
            used = cells;
        }
        total += rows;
    }
    total.clamp(1, u16::MAX as usize) as u16
}

/// Draw the frame of a screen and return the area for its content.
///
/// `place` names the screen. Parts separated by " · " become a path; a
/// last part "step N of M" is shown at the right. `keys` lists the keys that
/// apply on this screen.
pub fn frame(f: &mut Frame<'_>, place: &str, keys: &[(&str, &str)]) -> Rect {
    let area = f.area();
    let caption = caption();
    let hints = hint_lines(keys, area.width);
    let guide_rows = caption.as_ref().map_or(0, |c| {
        (rows(&c.text, area.width.saturating_sub(4)) + 2).min(area.height / 3)
    });
    let areas = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(guide_rows),
        Constraint::Length(hints.len() as u16),
    ])
    .split(area);

    // Header: the product, where you are, and the step at the right.
    let mut parts: Vec<&str> = place.split(" · ").filter(|p| !p.is_empty()).collect();
    let step = parts
        .last()
        .filter(|p| p.starts_with("step ") && p.contains(" of "))
        .copied();
    if step.is_some() {
        parts.pop();
    }
    let mut spans = vec![
        Span::styled(" LIBRARIAN ", accent()),
        Span::styled("│ ", border()),
    ];
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" › ", muted()));
        }
        spans.push(Span::styled(
            part.to_string(),
            if i + 1 == parts.len() {
                strong()
            } else {
                muted()
            },
        ));
    }
    let left: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    if let Some(step) = step {
        let right = step.chars().count() + 1;
        let gap = (area.width as usize).saturating_sub(left + right);
        if gap > 0 {
            spans.push(Span::raw(" ".repeat(gap)));
            spans.push(Span::styled(format!("{step} "), muted()));
        }
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(border()),
        ),
        areas[0],
    );

    // The guided tour's caption sits just above the keys.
    if let Some(c) = caption {
        f.render_widget(
            Paragraph::new(c.text.clone())
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(guide())
                        .title(Span::styled(
                            format!(" Guide {} of {} · {} ", c.step, c.total, c.heading),
                            guide(),
                        )),
                ),
            areas[2],
        );
    }
    f.render_widget(Paragraph::new(hints), areas[3]);
    // A little air between the frame and the content.
    let body = areas[1];
    Rect {
        x: body.x + 1,
        width: body.width.saturating_sub(2),
        ..body
    }
}

/// A progress bar of `width` cells for a fraction from 0 to 1.
pub fn bar(ratio: f64, width: usize) -> String {
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = (ratio * width as f64).round() as usize;
    format!(
        "{}{}",
        "█".repeat(filled),
        "░".repeat(width - filled.min(width))
    )
}

/// A spinner frame for a counter that grows ten times a second.
pub fn spinner(tick: u64) -> &'static str {
    ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][(tick % 10) as usize]
}

/// 12345678 as "12,345,678".
pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A duration in seconds as "42 s", "3 min 05 s" or "1 h 02 min".
pub fn elapsed(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{} h {:02} min", s / 3600, s % 3600 / 60)
    }
}
