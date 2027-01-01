//! Shared terminal controls used by onboarding, setup and the dashboard.
use crate::theme;
use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    layout::{Constraint, Layout},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use zeroize::Zeroizing;

/// A terminal multiplexer can close its PTY without delivering SIGHUP to this
/// process. Crossterm 0.29's Unix event reader then loops inside read(2) on
/// EOF. Observe the same hangup separately, while the interactive session is
/// active, so the dashboard exits as it would on SIGHUP. Queued workers are
/// independent processes.
#[cfg(unix)]
fn watch_terminal() -> Result<std::os::unix::net::UnixStream> {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::os::unix::net::UnixStream;
    let (guard, cancel) = UnixStream::pair()?;
    std::thread::Builder::new()
        .name("librarian-terminal-hangup".into())
        .spawn(move || {
            let input = std::io::stdin();
            let mut fds = [
                PollFd::new(&cancel, PollFlags::IN),
                PollFd::new(&input, PollFlags::IN),
            ];
            loop {
                match poll(&mut fds, None) {
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(_) => return,
                    Ok(_) if !fds[0].revents().is_empty() => return,
                    Ok(_)
                        if fds[1]
                            .revents()
                            .intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL) =>
                    {
                        std::process::exit(0)
                    }
                    // Let the event reader consume actual keystrokes.
                    Ok(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
    Ok(guard)
}

pub fn with_terminal<T>(
    work: impl FnOnce(&mut ratatui::DefaultTerminal) -> Result<T>,
) -> Result<T> {
    use std::io::IsTerminal;
    anyhow::ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "This screen needs an interactive terminal. Supply explicit CLI arguments for scripts."
    );
    use crossterm::{
        event::{DisableBracketedPaste, EnableBracketedPaste},
        execute,
    };
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = execute!(std::io::stdout(), DisableBracketedPaste);
            ratatui::restore();
        }
    }
    // On macOS a /dev/tty redirect passes isatty, but kqueue rejects the
    // reader and poll reports POLLNVAL. Check the actual reader before the
    // watcher can exit during setup and leave the shell in raw mode.
    #[cfg(target_os = "macos")]
    event::poll(Duration::ZERO).context(
        "macOS cannot monitor this keyboard. Run directly in the terminal without </dev/tty, or use the terminal device printed by tty",
    )?;
    #[cfg(unix)]
    let _hangup = watch_terminal()?;
    let mut terminal = ratatui::init();
    let _restore = Restore;
    // Some hosts preserve the screen on entry. The first frame omits
    // blank cells, so clear the alternate screen before drawing.
    terminal.clear()?;
    execute!(std::io::stdout(), EnableBracketedPaste)?;
    work(&mut terminal)
}

#[derive(Debug)]
pub struct SaveExit;
impl std::fmt::Display for SaveExit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Progress saved; exit requested")
    }
}
impl std::error::Error for SaveExit {}
fn exit_key(k: KeyEvent) -> Result<()> {
    if k.code == KeyCode::Char('s') && k.modifiers.contains(KeyModifiers::CONTROL) {
        return Err(SaveExit.into());
    }
    Ok(())
}
pub fn movement(code: KeyCode) -> Option<isize> {
    match code {
        KeyCode::Up | KeyCode::Left | KeyCode::BackTab => Some(-1),
        KeyCode::Down | KeyCode::Right | KeyCode::Tab => Some(1),
        _ => None,
    }
}
pub fn activate(code: KeyCode) -> bool {
    matches!(code, KeyCode::Enter | KeyCode::Char(' '))
}
pub fn advance(selected: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        0
    } else {
        (selected as isize + delta).rem_euclid(count as isize) as usize
    }
}
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}
pub fn key() -> Result<Option<KeyEvent>> {
    if !event::poll(Duration::from_millis(100))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Key(k) if k.kind == KeyEventKind::Press => {
            exit_key(k)?;
            Ok(Some(k))
        }
        _ => Ok(None),
    }
}
// A timeout has no effect on a static sheet. Avoid rebuilding every line while
// the operator reads. Never apply a key to controls drawn for a different size.
pub fn stable_key(
    terminal: &ratatui::DefaultTerminal,
    drawn: ratatui::layout::Rect,
) -> Result<Option<KeyEvent>> {
    loop {
        let pressed = key()?;
        let now = terminal.size()?;
        if now.width != drawn.width || now.height != drawn.height {
            return Ok(None);
        }
        if pressed.is_some() {
            return Ok(pressed);
        }
    }
}

pub fn enlarge(f: &mut ratatui::Frame<'_>) {
    let area = f.area();
    f.render_widget(ratatui::widgets::Clear, area);
    f.render_widget(
        Paragraph::new("Enlarge terminal\nEsc to go back").style(theme::warning()),
        area,
    );
}

fn back(key: KeyEvent) -> bool {
    key.code == KeyCode::Esc
}

pub fn choose(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    labels: &[String],
    initial: usize,
) -> Result<Option<usize>> {
    choose_impl(
        terminal,
        title,
        description,
        labels,
        initial,
        ChoiceMode::List,
    )
}
pub fn expand_path(value: &str) -> PathBuf {
    // Only paired outer quotes are syntax. Apostrophes and spaces in a path
    // selected by the browser belong to the actual filename.
    let value = if value.len() >= 2
        && ((value.starts_with('\"') && value.ends_with('\"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    };
    if (value == "~" || value.starts_with("~/") || value.starts_with("~\\"))
        && let Some(home_dir) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        let root = PathBuf::from(home_dir);
        return if value == "~" {
            root
        } else {
            root.join(&value[2..])
        };
    }
    PathBuf::from(value)
}

pub fn path_form(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    labels: &[String],
    initial: usize,
) -> Result<Option<usize>> {
    choose_impl(
        terminal,
        title,
        description,
        labels,
        initial,
        ChoiceMode::Paths,
    )
}

/// One row of a list. Text after "  · " is secondary and drawn muted; a
/// leading "[x]" or "[ ]" box is drawn as a check box.
fn row(label: &str) -> Line<'static> {
    let label = clean(label);
    let mut spans = Vec::new();
    let (main, rest) = match label.split_once("  · ") {
        Some((main, rest)) => (main.to_owned(), Some(rest.to_owned())),
        None => (label.clone(), None),
    };
    let trimmed = main.trim_start();
    let indent = &main[..main.len() - trimmed.len()];
    if let Some(after) = trimmed.strip_prefix("[x]") {
        spans.push(Span::raw(indent.to_owned()));
        spans.push(Span::styled("[x]", theme::success()));
        spans.push(Span::raw(after.to_owned()));
    } else if let Some(after) = trimmed.strip_prefix("[ ]") {
        spans.push(Span::raw(indent.to_owned()));
        spans.push(Span::styled("[ ]", theme::muted()));
        spans.push(Span::raw(after.to_owned()));
    } else {
        spans.push(Span::raw(main));
    }
    if let Some(rest) = rest {
        spans.push(Span::styled(format!("  · {rest}"), theme::muted()));
    }
    Line::from(spans)
}

/// The first choice must leave the project and its outputs unchanged.
/// Typing cannot filter it away or select an affirmative answer.
pub fn confirm(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    labels: &[String],
) -> Result<Option<usize>> {
    choose_impl(terminal, title, description, labels, 0, ChoiceMode::Confirm)
}

#[derive(Clone, Copy, PartialEq)]
enum ChoiceMode {
    List,
    Paths,
    Confirm,
}

fn choose_impl(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    labels: &[String],
    initial: usize,
    mode: ChoiceMode,
) -> Result<Option<usize>> {
    let paths = mode == ChoiceMode::Paths;
    let confirm = mode == ChoiceMode::Confirm;
    let required_width = if confirm {
        labels
            .iter()
            .map(|label| row(label).width() + 4)
            .max()
            .unwrap_or(0)
            .max(32)
    } else {
        0
    };
    let mut selected = initial.min(labels.len().saturating_sub(1));
    let mut query = String::new();
    let mut description_scroll = 0u16;
    loop {
        let visible = labels
            .iter()
            .enumerate()
            .filter(|(_, s)| s.to_lowercase().contains(&query.to_lowercase()))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if !visible.contains(&selected) {
            selected = visible.first().copied().unwrap_or(0);
        }
        let few = labels.len() <= 7;
        let keys: &[(&str, &str)] = if confirm {
            &[
                ("↑↓", "move"),
                ("Enter", "choose"),
                ("N", "reset"),
                ("Esc", "back"),
                ("PgUp/PgDn", "review"),
                ("Ctrl+S", "save & exit"),
            ]
        } else if paths {
            &[
                ("↑↓", "move"),
                ("Enter", "activate"),
                ("Ctrl+B", "browse"),
                ("e", "type a path"),
                ("Esc", "back"),
                ("Ctrl+S", "save & exit"),
            ]
        } else {
            if few {
                &[
                    ("↑↓", "move"),
                    ("Enter", "choose"),
                    ("Esc", "back"),
                    ("PgUp/PgDn", "scroll text"),
                    ("Ctrl+S", "save & exit"),
                ]
            } else {
                &[
                    ("↑↓", "move"),
                    ("Enter", "choose"),
                    ("Esc", "back"),
                    ("type", "filter"),
                    ("PgUp/PgDn", "scroll text"),
                    ("Ctrl+S", "save & exit"),
                ]
            }
        };
        let mut ready = !confirm;
        let mut scroll_step = 5;
        let mut more = false;
        let drawn = terminal
            .draw(|f| {
                let body = theme::frame(f, title, keys);
                let description = theme::hang(description, body.width);
                let description = description.as_str();
                let paragraph = Paragraph::new(description).wrap(Wrap { trim: false });
                let rows = if description.is_empty() {
                    0
                } else {
                    u16::try_from(paragraph.line_count(body.width)).unwrap_or(u16::MAX)
                };
                let wanted = rows.saturating_add(u16::from(rows > 0));
                // Show every confirmation choice. Ordinary lists keep five rows.
                let list_min = if confirm {
                    u16::try_from(labels.len())
                        .unwrap_or(u16::MAX)
                        .saturating_add(2)
                } else {
                    5
                };
                let room = body.height.saturating_sub(list_min);
                if confirm {
                    if usize::from(body.width) < required_width
                        || body.height < list_min.saturating_add(rows.min(3))
                    {
                        enlarge(f);
                        return;
                    }
                    ready = true;
                    scroll_step = room.clamp(1, 5);
                }
                let text_rows = wanted.min(room);
                // The blank line between text and choices is not scrollable.
                // Recheck after a resize, even if no navigation key was pressed.
                let limit = rows.saturating_sub(text_rows);
                description_scroll = description_scroll.min(limit);
                more = confirm && description_scroll < limit;
                // The list is as tall as its items, up to the room that is left.
                let list_rows = u16::try_from(visible.len())
                    .unwrap_or(u16::MAX)
                    .saturating_add(2)
                    .max(3)
                    .min(body.height.saturating_sub(text_rows));
                let areas = Layout::vertical([
                    Constraint::Length(text_rows),
                    Constraint::Length(list_rows),
                    Constraint::Min(0),
                ])
                .split(body);
                f.render_widget(paragraph.scroll((description_scroll, 0)), areas[0]);
                let items = visible
                    .iter()
                    .map(|i| ListItem::new(row(&labels[*i])))
                    .collect::<Vec<_>>();
                let mut state = ListState::default();
                state.select(visible.iter().position(|i| *i == selected));
                let heading = if more {
                    "PgDn to review before confirming".into()
                } else if !query.is_empty() {
                    format!("Filter: {query}")
                } else if limit > 0 {
                    "Choose · PgUp/PgDn scroll text".into()
                } else {
                    "Choose".into()
                };
                f.render_stateful_widget(
                    List::new(items)
                        .highlight_symbol("› ")
                        .highlight_style(theme::selected())
                        .block(theme::pane(&heading, true)),
                    areas[1],
                    &mut state,
                );
            })?
            .area;
        let Some(k) = stable_key(terminal, drawn)? else {
            if confirm {
                selected = 0;
                description_scroll = 0;
            }
            continue;
        };
        if back(k) {
            return Ok(None);
        }
        if !ready || (confirm && matches!(k.code, KeyCode::Char('n' | 'N'))) {
            selected = 0;
            description_scroll = 0;
            continue;
        }
        if k.code == KeyCode::PageDown {
            description_scroll = description_scroll.saturating_add(scroll_step);
            continue;
        }
        if k.code == KeyCode::PageUp {
            description_scroll = description_scroll.saturating_sub(scroll_step);
            continue;
        }
        if paths && selected < 2 {
            if k.code == KeyCode::Char('b') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return Ok(Some(selected));
            }
            if k.code == KeyCode::Char('e') && k.modifiers.is_empty() {
                return Ok(Some(selected + labels.len()));
            }
        }
        if k.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            continue;
        }
        if let Some(delta) = movement(k.code) {
            if !visible.is_empty() {
                let i = visible.iter().position(|i| *i == selected).unwrap_or(0);
                selected = visible[advance(i, delta, visible.len())];
            }
        } else if activate(k.code) && !visible.is_empty() {
            if !confirm || (k.code == KeyCode::Enter && (selected == 0 || !more)) {
                return Ok(Some(selected));
            }
        } else if k.code == KeyCode::Backspace {
            query.pop();
        } else if let KeyCode::Char(c) = k.code
            && mode == ChoiceMode::List
            && !k
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && query.len() < 128
        {
            query.push(c);
        }
    }
}

pub(crate) fn choose_packs(
    t: &mut ratatui::DefaultTerminal,
    previous: Option<librarian_core::studio::TesseractLanguages>,
) -> Result<Option<librarian_core::studio::TesseractLanguages>> {
    let installed = match librarian_native::ocr::tesseract_languages() {
        Ok(names) => names,
        Err(err) => {
            notice(t, "Tesseract unavailable", &format!("{err:#}"))?;
            return Ok(None);
        }
    };
    let names: Vec<_> = installed
        .iter()
        .filter(|s| {
            s.parse::<librarian_core::studio::TesseractLanguages>()
                .is_ok()
        })
        .map(String::as_str)
        .collect();
    if names.is_empty() {
        notice(
            t,
            "Tesseract languages",
            "No supported language packs were found.",
        )?;
        return Ok(None);
    }
    let hint = format!(
        "Join names with + in reading order. Installed packs include {}",
        names.join(", ")
    );
    let first = if let Some(packs) = &previous
        && packs.as_str().split('+').all(|p| names.contains(&p))
    {
        packs.as_str()
    } else if names.contains(&"eng") {
        "eng"
    } else {
        names.first().copied().unwrap_or_default()
    };
    loop {
        let Some(packs) = input(t, "Tesseract languages", &hint, first, false)? else {
            return Ok(None);
        };
        let packs = packs.trim();
        if let Ok(languages) = packs.parse()
            && packs.split('+').all(|p| names.contains(&p))
        {
            return Ok(Some(languages));
        }
        notice(
            t,
            "Tesseract languages",
            "Choose distinct installed language names such as eng or mar+eng.",
        )?;
    }
}

// Keep the insertion point visible even for long paths and editorial prompts.
// The underlying value is unchanged; this only chooses the visible window.
fn input_window(text: &str, cursor: usize, width: usize) -> String {
    let mut start = cursor;
    let mut used = 0;
    let left_budget = width.saturating_sub(4);
    for (i, c) in text[..cursor].char_indices().rev() {
        let cells = ratatui::text::Span::raw(c.to_string()).width();
        if used + cells > left_budget {
            break;
        }
        used += cells;
        start = i;
    }
    let mut result = if start > 0 {
        "…".to_owned()
    } else {
        String::new()
    };
    result.extend(
        text[start..cursor]
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c }),
    );
    result.push('▏');
    used += 1 + usize::from(start > 0);
    for c in text[cursor..].chars() {
        let c = if c.is_control() { ' ' } else { c };
        let cells = ratatui::text::Span::raw(c.to_string()).width();
        if used + cells > width {
            break;
        }
        result.push(c);
        used += cells;
    }
    result
}

pub fn input(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    initial: &str,
    secret: bool,
) -> Result<Option<Zeroizing<String>>> {
    const MAX_BYTES: usize = 16_384;
    let mut too_long = false;
    let mut text = Zeroizing::new(initial.to_owned());
    let mut cursor = text.len();
    let keys: &[(&str, &str)] = &[
        ("Enter", "accept"),
        ("Esc", "back"),
        ("←→", "move cursor"),
        ("Ctrl+U", "clear"),
        ("Ctrl+S", "save & exit"),
    ];
    loop {
        terminal.draw(|f| {
            let body = theme::frame(f, title, keys);
            let text_rows = (theme::rows(description, body.width) + 1)
                .min(body.height.saturating_sub(4));
            let areas = Layout::vertical([
                Constraint::Length(text_rows),
                Constraint::Length(3),
                Constraint::Min(0),
            ])
            .split(body);
            f.render_widget(
                Paragraph::new(description).wrap(Wrap { trim: false }),
                areas[0],
            );
            let display = if secret {
                format!(
                    "{}▏{}",
                    "•".repeat(
                        text[..cursor]
                            .chars()
                            .count()
                            .min(areas[1].width.saturating_sub(4) as usize)
                    ),
                    "•".repeat(text[cursor..].chars().count().min(20))
                )
            } else {
                input_window(&text, cursor, areas[1].width.saturating_sub(2) as usize)
            };
            f.render_widget(
                Paragraph::new(display).block(theme::pane(
                    if secret {
                        "API key · shown as dots · paste with your terminal's paste"
                    } else {
                        "Type here"
                    },
                    true,
                )),
                areas[1],
            );
            f.render_widget(
                Paragraph::new(if too_long {
                    "Input exceeds 16,384 bytes. Edit the field or clear it with Ctrl+U before accepting."
                } else {
                    "Spaces are ordinary text here. Ctrl+S keeps answers already accepted and discards this one."
                })
                .style(if too_long { theme::error() } else { theme::muted() })
                .wrap(Wrap { trim: false }),
                areas[2],
            );
        })?;
        // This field has no background updates. Wake for a real event,
        // including paste and resize, without repainting on an idle timer.
        match event::read()? {
            Event::Paste(value) => {
                let value = Zeroizing::new(value);
                let value = value.trim_end_matches(['\n', '\r']);
                if text.len().saturating_add(value.len()) > MAX_BYTES {
                    // Ignoring a failed paste can turn an empty field into a request for all pages.
                    too_long = true;
                } else if !value.is_empty() {
                    text.insert_str(cursor, value);
                    cursor += value.len();
                    too_long = false;
                }
            }
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                exit_key(k)?;
                if back(k) {
                    return Ok(None);
                }
                match k.code {
                    KeyCode::Enter if !too_long => return Ok(Some(text)),
                    KeyCode::Left => {
                        cursor = text[..cursor]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                    }
                    KeyCode::Right => {
                        if let Some(c) = text[cursor..].chars().next() {
                            cursor += c.len_utf8();
                        }
                    }
                    KeyCode::Home => cursor = 0,
                    KeyCode::End => cursor = text.len(),
                    KeyCode::Backspace if cursor > 0 => {
                        let start = text[..cursor].char_indices().next_back().unwrap().0;
                        text.replace_range(start..cursor, "");
                        cursor = start;
                        too_long = false;
                    }
                    KeyCode::Delete if cursor < text.len() => {
                        let end = cursor + text[cursor..].chars().next().unwrap().len_utf8();
                        text.replace_range(cursor..end, "");
                        too_long = false;
                    }
                    KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                        text.clear();
                        cursor = 0;
                        too_long = false;
                    }
                    KeyCode::Char(c)
                        if !k
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                            && !c.is_control() =>
                    {
                        too_long = text.len() + c.len_utf8() > MAX_BYTES;
                        if !too_long {
                            text.insert(cursor, c);
                            cursor += c.len_utf8();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

pub fn notice(terminal: &mut ratatui::DefaultTerminal, title: &str, body: &str) -> Result<()> {
    notice_keys(terminal, title, body, &[]).map(|_| ())
}

/// A reading screen with extra letter keys. Returns the letter pressed, or
/// `None` when the screen was closed.
pub fn notice_keys(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    body: &str,
    extra: &[(char, &str)],
) -> Result<Option<char>> {
    notice_from(terminal, title, body, extra, &mut 0)
}

/// Reenter the same reading position after an action opens another screen.
pub fn notice_from(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    body: &str,
    extra: &[(char, &str)],
    position: &mut u16,
) -> Result<Option<char>> {
    let mut scroll = *position;
    let letters: Vec<(String, &str)> = extra.iter().map(|(c, l)| (c.to_string(), *l)).collect();
    loop {
        let mut keys: Vec<(&str, &str)> = letters.iter().map(|(c, l)| (c.as_str(), *l)).collect();
        keys.extend([
            ("↑↓", "scroll"),
            ("PgUp/PgDn", "page"),
            ("Enter/Esc", "close"),
            ("Ctrl+S", "save & exit"),
        ]);
        let mut total = 0u16;
        terminal.draw(|f| {
            let area = theme::frame(f, title, &keys);
            // The pane's border takes two columns and two rows.
            total = theme::rows(body, area.width.saturating_sub(2));
            let visible = area.height.saturating_sub(2);
            scroll = scroll.min(total.saturating_sub(visible));
            let position = if total > visible {
                format!(
                    "lines {}–{} of {}",
                    scroll + 1,
                    (scroll + visible).min(total),
                    total
                )
            } else {
                String::new()
            };
            let mut block = theme::pane(title.split(" · ").last().unwrap_or(title), true);
            if !position.is_empty() {
                block = block.title_bottom(Line::from(Span::styled(
                    format!(" {position} "),
                    theme::muted(),
                )));
            }
            f.render_widget(
                Paragraph::new(body)
                    .wrap(Wrap { trim: false })
                    .scroll((scroll, 0))
                    .block(block),
                area,
            );
        })?;
        if let Some(k) = key()? {
            if let KeyCode::Char(c) = k.code
                && k.modifiers.is_empty()
                && extra.iter().any(|(letter, _)| *letter == c)
            {
                *position = scroll;
                return Ok(Some(c));
            }
            if back(k) || activate(k.code) || k.code == KeyCode::Char('x') {
                return Ok(None);
            }
            match k.code {
                KeyCode::PageDown => scroll = scroll.saturating_add(15),
                KeyCode::PageUp => scroll = scroll.saturating_sub(15),
                KeyCode::Home => scroll = 0,
                KeyCode::End => scroll = total,
                code => {
                    if let Some(delta) = movement(code) {
                        scroll = scroll.saturating_add_signed(delta as i16);
                    }
                }
            }
        }
    }
}

/// A saved form uses a string that will be expanded again on submission.
/// Do not let replacement characters select another, similarly named file.
pub fn browse_field(
    terminal: &mut ratatui::DefaultTerminal,
    start: &Path,
    directories_only: bool,
) -> Result<Option<String>> {
    let Some(path) = browse(terminal, start, directories_only)? else {
        return Ok(None);
    };
    if let Some(value) = path.to_str()
        && expand_path(value) == path
    {
        return Ok(Some(value.to_owned()));
    }
    notice(
        terminal,
        "The selection was not changed",
        "This form cannot store that path exactly. Choose a UTF-8 path or use the Parse command directly.",
    )?;
    Ok(None)
}

pub fn browse(
    terminal: &mut ratatui::DefaultTerminal,
    start: &Path,
    directories_only: bool,
) -> Result<Option<PathBuf>> {
    let mut folder = if start.is_dir() {
        start.to_owned()
    } else {
        start
            .parent()
            .filter(|p| p.is_dir())
            .unwrap_or(Path::new("."))
            .to_owned()
    }
    .canonicalize()?;
    let mut history = Vec::new();
    let mut selected = 0usize;
    let mut message = String::new();
    loop {
        let mut entries = std::fs::read_dir(&folder)
            .with_context(|| format!("Cannot read {}", folder.display()))?
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_type()
                    .is_ok_and(|t| !t.is_symlink() && (!directories_only || t.is_dir()))
            })
            .map(|e| e.path())
            .collect::<Vec<_>>();
        entries.sort_by_key(|p| (!p.is_dir(), p.file_name().map(|s| s.to_os_string())));
        selected = selected.min(entries.len().saturating_sub(1));
        let mut keys: Vec<(&str, &str)> = vec![
            ("↑↓", "move"),
            (
                "Enter",
                if directories_only {
                    "open folder"
                } else {
                    "open folder / pick file"
                },
            ),
            ("Space", "pick this folder"),
            ("Backspace", "parent"),
            ("/", "type a path"),
        ];
        if directories_only {
            keys.push(("n", "new folder"));
        }
        keys.extend([("Esc", "back"), ("Ctrl+S", "save & exit")]);
        terminal.draw(|f| {
            let body = theme::frame(
                f,
                if directories_only {
                    "Choose a folder"
                } else {
                    "Choose a file or folder"
                },
                &keys,
            );
            let areas = Layout::vertical([
                Constraint::Length(2),
                Constraint::Min(3),
                Constraint::Length(u16::from(!message.is_empty())),
            ])
            .split(body);
            f.render_widget(
                Paragraph::new(vec![
                    Line::from(vec![
                        Span::styled("Inside  ", theme::muted()),
                        Span::styled(clean(&folder.to_string_lossy()), theme::strong()),
                    ]),
                    Line::from(Span::styled(
                        if directories_only {
                            "Enter opens a folder. Space picks the folder you are inside."
                        } else {
                            "Enter opens a folder or picks a file. Space picks the folder you are inside."
                        },
                        theme::muted(),
                    )),
                ]),
                areas[0],
            );
            let items = entries
                .iter()
                .map(|p| {
                    let name = clean(&p.file_name().unwrap_or_default().to_string_lossy());
                    ListItem::new(if p.is_dir() {
                        Line::from(vec![
                            Span::styled("▸ ", theme::accent()),
                            Span::styled(format!("{name}/"), theme::strong()),
                        ])
                    } else {
                        Line::from(vec![Span::raw("  "), Span::raw(name)])
                    })
                })
                .collect::<Vec<_>>();
            let mut state = ListState::default();
            state.select((!entries.is_empty()).then_some(selected));
            f.render_stateful_widget(
                List::new(items)
                    .highlight_symbol("› ")
                    .highlight_style(theme::selected())
                    .block(theme::pane(
                        &format!(
                            "{} item{}",
                            entries.len(),
                            if entries.len() == 1 { "" } else { "s" }
                        ),
                        true,
                    )),
                areas[1],
                &mut state,
            );
            f.render_widget(
                Paragraph::new(Span::styled(message.clone(), theme::warning())),
                areas[2],
            );
        })?;
        let Some(k) = key()? else {
            continue;
        };
        if back(k) {
            if let Some((previous, index)) = history.pop() {
                folder = previous;
                selected = index;
                continue;
            }
            return Ok(None);
        }
        if let Some(delta) = movement(k.code) {
            selected = advance(selected, delta, entries.len());
            continue;
        }
        if k.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            continue;
        }
        let target = match k.code {
            KeyCode::Char(' ') => return Ok(Some(folder)),
            KeyCode::Enter => entries.get(selected).cloned(),
            KeyCode::Backspace => folder.parent().map(Path::to_owned),
            KeyCode::Char('/') => input(
                terminal,
                "Go to folder",
                "Enter a folder path. ~ expands to your home folder.",
                folder.to_str().unwrap_or_default(),
                false,
            )?
            .map(|p| expand_path(&p)),
            KeyCode::Char('n') if directories_only => {
                if let Some(name) = input(
                    terminal,
                    "Create folder",
                    "Enter the new folder name.",
                    "",
                    false,
                )? {
                    if name.is_empty()
                        || name.contains(['/', '\\'])
                        || matches!(name.as_str(), "." | "..")
                    {
                        message = "Use a single folder name".into();
                    } else {
                        let path = folder.join(name.as_str());
                        if let Err(e) = librarian_native::studio::check_output_folder(&folder) {
                            message = e.to_string();
                            continue;
                        }
                        match std::fs::create_dir(&path) {
                            Ok(()) => {
                                history.push((folder, selected));
                                folder = path;
                                selected = 0;
                                message.clear();
                            }
                            Err(e) => message = e.to_string(),
                        }
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(path) = target {
            if path.is_dir() {
                if std::fs::read_dir(&path).is_ok() {
                    history.push((folder, selected));
                    folder = path;
                    selected = 0;
                    message.clear();
                } else {
                    message = "Cannot read that folder".into();
                }
            } else if path.is_file() && !directories_only {
                return Ok(Some(path));
            } else {
                message = "Choose an accessible folder".into();
            }
        }
    }
}

/// How an automatic step was left.
pub enum Ended<T> {
    /// The work completed and the user continued.
    Continue(T),
    /// The user went back. The result is present if the work had completed.
    Back(Option<T>),
}

/// Run an automatic step and continue with its result. Esc returns `None`.
pub fn task<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(mpsc::Sender<String>, Arc<AtomicBool>) -> Result<T> + Send + 'static,
) -> Result<Option<T>> {
    Ok(match task_ended(terminal, title, description, work)? {
        Ended::Continue(value) => Some(value),
        Ended::Back(_) => None,
    })
}

/// Run an automatic step. Esc while the work runs cancels it. Esc after the
/// work has completed goes back and still hands over the result, so that a
/// completed step need not be repeated.
pub fn task_ended<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(mpsc::Sender<String>, Arc<AtomicBool>) -> Result<T> + Send + 'static,
) -> Result<Ended<T>> {
    let (messages, updates) = mpsc::channel();
    run_task(
        terminal,
        title,
        description,
        move |flag| work(messages, flag),
        || updates.try_iter().last(),
        TaskMode::Setup,
    )
}

/// Only the newest update is useful to the display. The worker sends its
/// final report last, before returning the separate operation result.
#[derive(Clone, Default)]
pub(crate) struct StudioProgress(Arc<std::sync::Mutex<Option<String>>>);

impl StudioProgress {
    pub(crate) fn send(&self, message: String) -> Result<(), mpsc::SendError<String>> {
        match self.0.lock() {
            Ok(mut slot) => {
                *slot = Some(message);
                Ok(())
            }
            Err(_) => Err(mpsc::SendError(message)),
        }
    }

    fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// Studio owns its worker until it exits. Back preserves even a partial result;
/// the caller must inspect the value for completion, not infer it from navigation.
pub(crate) fn studio_task<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(StudioProgress, Arc<AtomicBool>) -> Result<T> + Send + 'static,
) -> Result<Ended<T>> {
    studio_work(terminal, title, description, work, TaskMode::Studio)
}

/// The caller presents the results of a read-only check itself. Retain
/// ownership through cancellation, but skip the progress-only report.
pub(crate) fn studio_check<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(StudioProgress, Arc<AtomicBool>) -> Result<T> + Send + 'static,
) -> Result<Ended<T>> {
    studio_work(terminal, title, description, work, TaskMode::StudioCheck)
}

fn studio_work<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(StudioProgress, Arc<AtomicBool>) -> Result<T> + Send + 'static,
    mode: TaskMode,
) -> Result<Ended<T>> {
    let updates = StudioProgress::default();
    let messages = updates.clone();
    run_task(
        terminal,
        title,
        description,
        move |flag| work(messages, flag),
        || updates.take(),
        mode,
    )
}

/// The caller has honoured a stop request before committing.
#[derive(Debug)]
pub(crate) struct StudioStopped;
impl std::fmt::Display for StudioStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stopped")
    }
}
impl std::error::Error for StudioStopped {}

pub(crate) fn studio_publish(
    t: &mut ratatui::DefaultTerminal,
    work: impl FnOnce(&StudioProgress) -> Result<String> + Send + 'static,
) -> Result<()> {
    let updates = StudioProgress::default();
    let messages = updates.clone();
    run_task(
        t,
        "PDF Studio · Export",
        "Export cannot be interrupted. Wait for the destination and coverage report.",
        move |_| {
            messages.send(work(&messages)?)?;
            Ok(())
        },
        || updates.take(),
        TaskMode::Publish,
    )?;
    Ok(())
}

/// Read-only discovery can return directly to its caller without a
/// completion screen. Escape discards the selection before any writes.
pub(crate) fn inspect<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(Arc<AtomicBool>) -> Result<T> + Send + 'static,
) -> Result<Option<T>> {
    Ok(
        match run_task(
            terminal,
            title,
            description,
            work,
            || None,
            TaskMode::Inspect,
        )? {
            Ended::Continue(value) => Some(value),
            Ended::Back(_) => None,
        },
    )
}

enum TaskMode {
    Inspect,
    Setup,
    Studio,
    StudioCheck,
    Publish,
}

struct StudioWorker {
    handle: Option<std::thread::JoinHandle<()>>,
    stop: Option<Arc<AtomicBool>>,
}

impl StudioWorker {
    fn request_stop(&mut self) {
        if let Some(flag) = self.stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn join(&mut self) -> Result<()> {
        if let Some(handle) = self.handle.take() {
            handle
                .join()
                .map_err(|_| anyhow::anyhow!("PDF Studio stopped unexpectedly"))?;
        }
        Ok(())
    }
}

impl Drop for StudioWorker {
    fn drop(&mut self) {
        if self.handle.is_some() {
            self.request_stop();
            let _ = self.join();
        }
    }
}

fn run_task<T: Send + 'static>(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    description: &str,
    work: impl FnOnce(Arc<AtomicBool>) -> Result<T> + Send + 'static,
    latest: impl Fn() -> Option<String>,
    mode: TaskMode,
) -> Result<Ended<T>> {
    let (send, receive) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let name = match mode {
        TaskMode::Setup | TaskMode::Inspect => "librarian-setup",
        TaskMode::Studio | TaskMode::StudioCheck | TaskMode::Publish => "librarian-studio",
    };
    let handle = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let _ = send.send(work(flag));
        })?;
    let mut studio = match mode {
        TaskMode::Setup | TaskMode::Inspect => {
            drop(handle);
            None
        }
        TaskMode::Studio | TaskMode::StudioCheck | TaskMode::Publish => Some(StudioWorker {
            handle: Some(handle),
            stop: Some(cancel.clone()),
        }),
    };
    let mut message = "Working…".to_string();
    let mut completed = None;
    let mut exiting = false;
    let mut scroll = 0u16;
    let mut tick = 0usize;
    loop {
        let stopping = studio.as_ref().is_some_and(|worker| worker.stop.is_none());
        if let Some(update) = latest() {
            message = update;
        }
        if completed.is_none() {
            let result = match receive.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) if studio.is_some() => {
                    Some(Err(anyhow::anyhow!("PDF Studio ended without a result")))
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!("Setup operation ended without a result")
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(mut result) = result {
                if let Some(worker) = &mut studio {
                    result = worker.join().and(result);
                    // The last send can race the frame's first read. Never replace
                    // the retained report with the temporary stopping prompt.
                    if let Some(last) = latest() {
                        message = last;
                    }
                    if exiting {
                        let report = match &result {
                            Ok(_) if stopping => format!("Work ended. Last update:\n{message}"),
                            Ok(_) => message,
                            Err(err) if err.is::<StudioStopped>() => {
                                "Stopped before saving.".into()
                            }
                            Err(err) => format!("Failed: {err:#}"),
                        };
                        notice(
                            terminal,
                            title,
                            &format!("{report}\n\nPress Enter to save and exit."),
                        )?;
                        return Err(SaveExit.into());
                    }
                    if result.as_ref().is_err_and(|err| err.is::<StudioStopped>()) {
                        return Ok(Ended::Back(None));
                    }
                    if stopping {
                        return Ok(Ended::Back(Some(result?)));
                    }
                }
                if matches!(mode, TaskMode::Inspect | TaskMode::StudioCheck) {
                    return Ok(Ended::Continue(result?));
                }
                completed = Some(result?);
            }
        }
        let report_visible = studio.is_some() && completed.is_some();
        let keys: &[(&str, &str)] = if report_visible {
            &[
                ("↑↓", "scroll"),
                ("Enter", "continue"),
                ("Esc", "back"),
                ("Ctrl+S", "save & exit"),
            ]
        } else if exiting {
            &[]
        } else if completed.is_some() {
            &[
                ("Enter", "continue"),
                ("Esc", "back (keeps this result)"),
                ("Ctrl+S", "save & exit"),
            ]
        } else if stopping || matches!(mode, TaskMode::Publish) {
            &[("Ctrl+S", "save & exit")]
        } else {
            &[("Esc", "stop and go back"), ("Ctrl+S", "save & exit")]
        };
        terminal.draw(|f| {
            let body = theme::frame(f, title, keys);
            if report_visible {
                let rows = theme::rows(&message, body.width.saturating_sub(2));
                scroll = scroll.min(rows.saturating_sub(body.height.saturating_sub(2)));
                f.render_widget(
                    Paragraph::new(message.as_str())
                        .scroll((scroll, 0))
                        .wrap(Wrap { trim: false })
                        .block(theme::pane("Report", true)),
                    body,
                );
                return;
            }
            let state = if completed.is_some() {
                Line::from(vec![
                    Span::styled("✓ ", theme::success()),
                    Span::styled(message.clone(), theme::strong()),
                ])
            } else {
                Line::from(vec![
                    Span::styled(format!("{} ", theme::spinner(tick as u64)), theme::accent()),
                    Span::raw(message.clone()),
                ])
            };
            let description = if exiting && matches!(mode, TaskMode::Publish) {
                "Waiting for export to finish. Review the report before exiting."
            } else if exiting {
                "Stop requested. Review the result before exiting."
            } else if stopping {
                "Stop requested. Waiting for the result."
            } else {
                description
            };
            let mut lines = vec![Line::from(description.to_owned()), Line::default(), state];
            if completed.is_some() {
                lines.push(Line::default());
                lines.push(Line::from(Span::styled(
                    "Done. Press Enter to continue.",
                    theme::muted(),
                )));
            }
            let height = (theme::rows(description, body.width.saturating_sub(2))
                + theme::rows(&message, body.width.saturating_sub(4))
                + if completed.is_some() { 4 } else { 2 }
                + 2)
            .min(body.height);
            let area =
                Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).split(body)[0];
            f.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(theme::pane(
                        if completed.is_some() {
                            "Done"
                        } else if stopping {
                            "Stopping"
                        } else {
                            "Working"
                        },
                        completed.is_none(),
                    )),
                area,
            );
        })?;
        tick += 1;
        let next = key();
        if let Some(worker) = &mut studio {
            if completed.is_none() && next.as_ref().is_err_and(|err| err.is::<SaveExit>()) {
                exiting = true;
                if matches!(mode, TaskMode::Studio | TaskMode::StudioCheck) {
                    worker.request_stop();
                }
                continue;
            }
        } else if next.is_err() {
            cancel.store(true, Ordering::Relaxed);
            if completed.is_none() {
                let _ = receive.recv_timeout(Duration::from_secs(2));
            }
        }
        if let Some(k) = next? {
            if report_visible && let Some(delta) = movement(k.code) {
                scroll = scroll.saturating_add_signed(delta as i16);
                continue;
            }
            if back(k) {
                if let Some(worker) = &mut studio {
                    if completed.is_some() {
                        return Ok(Ended::Back(completed));
                    }
                    if !matches!(mode, TaskMode::Publish) {
                        worker.request_stop();
                    }
                    continue;
                }
                cancel.store(true, Ordering::Relaxed);
                if completed.is_none() {
                    let _ = receive.recv_timeout(Duration::from_secs(2));
                }
                return Ok(Ended::Back(completed));
            }
            if (activate(k.code) || k.code == KeyCode::Char('x'))
                && let Some(value) = completed.take()
            {
                return Ok(Ended::Continue(value));
            }
        }
    }
}
