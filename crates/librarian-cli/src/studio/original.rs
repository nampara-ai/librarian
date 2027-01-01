//! Read-only, transient source view for a question in the proof sheet.
//! One character cell holds two vertically adjacent luminance samples.
use crate::{theme, ui};
use anyhow::{Result, ensure};
use crossterm::event::KeyCode;
use image::{GrayImage, imageops};
use librarian_native::studio::{Project, ReviewSheet};
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout, Rect},
    style::Color,
    widgets::Paragraph,
};
use std::path::Path;

fn display(
    f: &mut Frame<'_>,
    area: Rect,
    image: &GrayImage,
    zoom: u32,
    pan: &mut (u32, u32),
    focus: Option<&std::ops::Range<u32>>,
) {
    let area = if focus.is_some() && area.height > 1 {
        Rect::new(area.x, area.y + 1, area.width, area.height - 1)
    } else {
        area
    };
    if area.is_empty() {
        return;
    }
    let (cols, rows) = (
        u32::from(area.width).min(512),
        u32::from(area.height).min(128) * 2,
    );
    let scale =
        (cols as f32 / image.width() as f32).min(rows as f32 / image.height() as f32) * zoom as f32;
    let (w, h) = (
        (cols as f32 / scale).ceil() as u32,
        (rows as f32 / scale).ceil() as u32,
    );
    let (w, h) = (w.clamp(1, image.width()), h.clamp(1, image.height()));
    // Zoom about the visible center so a printed digit stays in view.
    // Clamp the center too. One key press reverses a pan at an edge.
    let x = pan.0.saturating_sub(w / 2).min(image.width() - w);
    let y = pan.1.saturating_sub(h / 2).min(image.height() - h);
    *pan = (x + w / 2, y + h / 2);
    let view = imageops::crop_imm(image, x, y, w, h);
    let width = ((w as f32 * scale).round() as u32).clamp(1, cols);
    let height = ((h as f32 * scale).round() as u32).clamp(1, rows);
    let pixels = imageops::resize(&*view, width, height, imageops::FilterType::Triangle);
    let left = area.x + (area.width - width as u16) / 2;
    let top = area.y + (area.height - height.div_ceil(2) as u16) / 2;
    let buf = f.buffer_mut();
    let plain = theme::plain();
    if let Some(focus) = focus
        && top > 0
    {
        // Reserve a row above the ink. Clip the marker to the part
        // actually visible after panning and zooming.
        let start = focus.start.clamp(x, x + w) - x;
        let end = focus.end.clamp(x, x + w) - x;
        if start < end {
            for col in start * width / w..(end * width).div_ceil(w) {
                buf[(left + col as u16, top - 1)]
                    .set_char('━')
                    .set_style(theme::accent());
            }
        }
    }
    for y in (0..height).step_by(2) {
        for x in 0..width {
            let a = pixels.get_pixel(x, y)[0];
            let b = if y + 1 < height {
                pixels.get_pixel(x, y + 1)[0]
            } else {
                255
            };
            let cell = &mut buf[(left + x as u16, top + (y / 2) as u16)];
            if plain {
                cell.set_char(match (a < 160, b < 160) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    _ => ' ',
                });
            } else {
                cell.set_char('▀')
                    .set_fg(Color::Rgb(a, a, a))
                    .set_bg(Color::Rgb(b, b, b));
            }
        }
    }
}

// Stay in the active proof-sheet filter, including a single repeated pair.
// Retain at most one crop. Never move the sheet onto an unseen question.
pub(super) fn show(
    terminal: &mut DefaultTerminal,
    project: &Project,
    library: &Path,
    sheet: &ReviewSheet,
    indices: &[usize],
    start: usize,
) -> Result<usize> {
    let mut cursor = start;
    let mut last = start;
    let mut zoom = 1u32;
    let mut context = false;
    'pages: loop {
        let number = indices[cursor];
        let q = &sheet.questions[number];
        let print = if context {
            project
                .question_context(library, sheet, number)
                .map(|(image, range)| (image, Some(range)))
        } else {
            project
                .question_image(library, sheet, number)
                .map(|image| (image, None))
        };
        let (image, focus) = match print {
            Ok(print) => print,
            Err(error) => {
                super::desk::error(terminal, error)?;
                return Ok(last);
            }
        };
        ensure!(
            image.width() > 0 && image.height() > 0,
            "Empty source detail"
        );
        let page = q.page;
        let number = number + 1;
        let center = (
            focus
                .as_ref()
                .map_or(image.width() / 2, |r| r.start + (r.end - r.start) / 2),
            image.height() / 2,
        );
        let mut pan = center;
        let keys = [
            ("c", if context { "Word only" } else { "Wider print" }),
            ("+/−", "Zoom"),
            ("Arrows", "Pan"),
            ("0", "Fit"),
            ("Esc", "Back"),
        ];
        let current = format!("Current   {}", ui::clean(&q.current));
        let proposed = format!("Option    {}", ui::clean(&q.alternative));
        let tip_text = if indices.len() > 1 {
            format!(
                "Read only · {}/{} · [ ] or PgUp/PgDn to browse · Esc to #{}",
                cursor + 1,
                indices.len(),
                number
            )
        } else {
            "Read only · For finer detail, Esc then p saves the page.".to_owned()
        };
        loop {
            let size = terminal.size()?;
            let mut visible = false;
            terminal.draw(|f| {
                let view = if context { "Context" } else { "Original" };
                let title = format!("{view} · Page {page} · Question {number} · {zoom}×");
                let area = theme::frame(f, &title, &keys);
                if area.width < 24 || area.height < 6 {
                    f.render_widget(Paragraph::new("Enlarge terminal or Esc"), area);
                    return;
                }
                visible = true;
                let [paper, a, b, tip] = Layout::vertical([
                    Constraint::Min(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                ])
                .areas(area);
                display(f, paper, &image, zoom, &mut pan, focus.as_ref());
                f.render_widget(Paragraph::new(current.as_str()).style(theme::strong()), a);
                f.render_widget(Paragraph::new(proposed.as_str()).style(theme::accent()), b);
                f.render_widget(Paragraph::new(tip_text.as_str()).style(theme::muted()), tip);
            })?;
            if visible {
                last = cursor;
            }
            loop {
                let Some(key) = ui::key()? else {
                    if terminal.size()? != size {
                        break;
                    }
                    continue;
                };
                let dx = (image.width() / (zoom * 4)).max(1);
                let dy = (image.height() / (zoom * 4)).max(1);
                match key.code {
                    KeyCode::Esc | KeyCode::Char('v') => return Ok(last),
                    _ if !visible => continue,
                    KeyCode::PageUp | KeyCode::Char('[') if cursor > 0 => {
                        cursor -= 1;
                        continue 'pages;
                    }
                    KeyCode::PageDown | KeyCode::Char(']') if cursor + 1 < indices.len() => {
                        cursor += 1;
                        continue 'pages;
                    }
                    KeyCode::Char('c') if key.modifiers.is_empty() => {
                        context = !context;
                        zoom = 1;
                        continue 'pages;
                    }
                    KeyCode::Char('0') => {
                        zoom = 1;
                        pan = center;
                    }
                    KeyCode::Char('+' | '=') if zoom < 8 => {
                        if zoom == 1 && context {
                            pan = center;
                        }
                        zoom *= 2;
                    }
                    KeyCode::Char('-') if zoom > 1 => {
                        zoom /= 2;
                    }
                    KeyCode::Left => pan.0 = pan.0.saturating_sub(dx),
                    KeyCode::Right => pan.0 = pan.0.saturating_add(dx),
                    KeyCode::Up => pan.1 = pan.1.saturating_sub(dy),
                    KeyCode::Down => pan.1 = pan.1.saturating_add(dy),
                    _ => continue,
                }
                break;
            }
        }
    }
}
