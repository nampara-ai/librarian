//! Read a search hit and its retained source in the terminal.
use crate::ui;
use anyhow::{Context, Result};
use librarian_native::{
    passage::{ImageTarget, Passage, Source, image_path},
    store::Library,
};
use std::{
    fmt::Write as _,
    path::Path,
    process::{Command, Stdio},
};

pub fn display_cell(s: &str) -> Result<librarian_native::passage::DisplayCell, String> {
    let mut fields = s.split(',');
    let message = "Use three positive numbers, such as --cell 1,3,2";
    let mut coordinate = || {
        fields
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .and_then(|n| n.checked_sub(1))
            .ok_or_else(|| message.to_owned())
    };
    let cell = librarian_native::passage::DisplayCell {
        line: coordinate()? as usize,
        row: coordinate()?,
        column: coordinate()?,
    };
    if fields.next().is_some() {
        return Err(message.to_owned());
    }
    Ok(cell)
}

pub fn open_file(path: &Path) -> Result<()> {
    let path = path
        .canonicalize()
        .with_context(|| format!("Cannot find {}", path.display()))?;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = Command::new("xdg-open");
    let mut child = command
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Cannot open {} in the system viewer", path.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn source_label(s: &Source) -> String {
    let e = &s.address;
    let mut parts = Vec::new();
    if e.page > 0 {
        parts.push(format!("Page {}", e.page));
    }
    if s.joined_table {
        parts.push("This page's part of a continued table".to_owned());
    }
    if let Some(cue) = &s.cue {
        parts.push(format!("{} – {}", cue.start, cue.end));
    }
    if let Some([start, end]) = e.original_bytes {
        parts.push(format!("Original bytes {start}..{end}"));
    }
    parts.push(e.observation.clone());
    if s.byte_basis != "unavailable" {
        parts.push(format!(
            "{} bytes {}..{}",
            s.byte_basis.replace('_', " "),
            e.start,
            e.end
        ));
    }
    if let Some(element) = &e.element {
        parts.push(element.clone());
    }
    if let Some(r) = e.region {
        parts.push(format!(
            "x {} y {} w {} h {} {}",
            r.x,
            r.y,
            r.w,
            r.h,
            s.region_unit.unwrap_or_default().replace('_', " ")
        ));
    }
    parts.join(" · ")
}

pub fn source_text(p: &Passage) -> String {
    let mut text = format!(
        "Retained original\n{}\nBLAKE3 {}\n",
        p.original_path.display(),
        p.original_blake3
    );
    if let Some(path) = &p.image_path {
        let _ = writeln!(text, "\nSource image\n{}", path.display());
    }
    let _ = writeln!(text, "\nPublished edition\n{}", p.edition_path);
    if let Some(slot) = p.display_cell {
        let disposition = match p.cell_resolution {
            Some(librarian_native::passage::Resolution::Exact) => "one source cell",
            Some(librarian_native::passage::Resolution::Combined) => "combined source cells",
            _ => "no verified position",
        };
        let _ = writeln!(
            text,
            "\nTable at line {}, row {}, cell {} · {disposition}",
            slot.line + 1,
            slot.row + 1,
            slot.column + 1
        );
    } else if let Some(find) = &p.find {
        let _ = writeln!(
            text,
            "\nSource cells matching {find:?} by text  ({})",
            p.matching_cells.len()
        );
        if !p.edition_sources.is_empty() {
            let _ = writeln!(
                text,
                "Sources for matching edited lines  {:?}",
                p.edition_sources
            );
        }
        if !p.matching_sources.is_empty() {
            let _ = writeln!(text, "Matching source blocks  {:?}", p.matching_sources);
        }
    }
    for (index, c) in p.matching_cells.iter().enumerate() {
        let region = if let Some(r) = c.region
            && p.cell_has_image(c)
        {
            format!(
                "x {} y {} w {} h {} {}",
                r.x,
                r.y,
                r.w,
                r.h,
                c.region_unit.unwrap_or_default().replace('_', " ")
            )
        } else {
            "no image region".into()
        };
        let place = match (c.record, c.observation) {
            (Some(n), _) => format!("record {n}"),
            (_, Some(n)) => format!("observation {}", n + 1),
            _ => format!("page {}", c.page),
        };
        let _ = writeln!(
            text,
            "Cell {index} · {place} · {} · row {}, column {} · {region}\n{}",
            c.element,
            c.row + 1,
            c.column + 1,
            c.text
        );
    }
    for warning in &p.source_warnings {
        let _ = writeln!(text, "{warning}");
    }
    if p.sources.is_empty() {
        text.push_str(
            "\nThis edition has no recorded mapping from this passage to a source location.\n",
        );
    } else {
        text.push_str("\nContributing source blocks\n");
    }
    for index in source_order(p) {
        let s = &p.sources[index];
        let _ = writeln!(text, "\nSource {index} · {}", source_label(s));
        if let Some(asset) = &s.address.asset {
            let _ = writeln!(text, "Image  assets/{asset}");
        }
        if let Some(reading) = &s.formatted_match {
            let _ = writeln!(
                text,
                "Match after Markdown formatting: {reading}\nOriginal source"
            );
        }
        if let Some(excerpt) = &s.excerpt {
            let _ = writeln!(text, "{excerpt}");
        }
    }
    text
}

// Keep a literal source match ahead of a whole edited-line correspondence.
fn source_order(p: &Passage) -> Vec<usize> {
    let mut order: Vec<_> = (0..p.sources.len()).collect();
    order.sort_by_key(|index| {
        (
            p.matching_sources.binary_search(index).is_err(),
            p.sources[*index].formatted_match.is_none(),
            p.edition_sources.binary_search(index).is_err(),
        )
    });
    order
}

fn viewer_result(terminal: &mut ratatui::DefaultTerminal, result: Result<()>) -> Result<()> {
    if let Err(error) = result {
        ui::notice(terminal, "Open file", &format!("{error:#}"))?;
    }
    Ok(())
}

pub fn read(
    terminal: &mut ratatui::DefaultTerminal,
    library: &Library,
    mut p: Passage,
) -> Result<()> {
    let title = format!("#{} · block {} · {}", p.job, p.block, p.title);
    let mut scroll = if let Some(at) = p.find.as_ref().and_then(|q| p.markdown.find(q)) {
        crate::theme::rows(&p.markdown[..at], terminal.size()?.width.saturating_sub(4))
            .saturating_sub(2)
    } else {
        0
    };
    loop {
        match ui::notice_from(
            terminal,
            &title,
            &p.markdown,
            &[('s', "sources"), ('f', "locate text"), ('o', "original")],
            &mut scroll,
        )? {
            Some('o') => viewer_result(
                terminal,
                library
                    .original_path(p.job)
                    .and_then(|path| open_file(&path)),
            )?,
            Some('s') => evidence_view(terminal, library, &p)?,
            Some('f') => {
                if let Some(find) = ui::input(
                    terminal,
                    "Locate source",
                    "Enter a quotation, number or other text from this passage.",
                    p.find.as_deref().unwrap_or(""),
                    false,
                )? {
                    p = library.passage(p.job, p.block, Some(find.as_str()))?;
                    evidence_view(terminal, library, &p)?;
                }
            }
            _ => return Ok(()),
        }
    }
}

fn evidence_view(
    terminal: &mut ratatui::DefaultTerminal,
    library: &Library,
    p: &Passage,
) -> Result<()> {
    let mut images: Vec<_> = p
        .matching_cells
        .iter()
        .enumerate()
        .filter(|(_, c)| p.cell_has_image(c))
        .map(|(index, c)| {
            (
                format!(
                    "Cell {index} · page {} · row {}, column {}  · {}",
                    c.page,
                    c.row + 1,
                    c.column + 1,
                    c.text
                ),
                ImageTarget::Cell(index),
            )
        })
        .collect();
    images.extend(
        source_order(p)
            .into_iter()
            .filter(|index| p.source_has_image(&p.sources[*index]))
            .map(|index| {
                let s = &p.sources[index];
                (
                    format!(
                        "Source {index} · {}  · {}",
                        source_label(s),
                        s.excerpt
                            .as_deref()
                            .unwrap_or("")
                            .chars()
                            .take(80)
                            .collect::<String>()
                    ),
                    ImageTarget::Source(index),
                )
            }),
    );
    let mut keys = vec![('o', "open original")];
    if !images.is_empty() {
        keys.push(('i', "source image"));
    }
    let evidence = source_text(p);
    loop {
        match ui::notice_keys(terminal, "Source evidence", &evidence, &keys)? {
            Some('o') => viewer_result(
                terminal,
                library
                    .original_path(p.job)
                    .and_then(|path| open_file(&path)),
            )?,
            Some('i') => {
                let labels = images
                    .iter()
                    .map(|(label, _)| label.clone())
                    .collect::<Vec<_>>();
                let index = if images.len() == 1 {
                    Some(0)
                } else {
                    ui::choose(
                        terminal,
                        "Source image",
                        "Choose a source region.",
                        &labels,
                        0,
                    )?
                };
                if let Some(i) = index {
                    viewer_result(
                        terminal,
                        image_path(library, p, images[i].1).and_then(|path| open_file(&path)),
                    )?;
                }
            }
            _ => break,
        }
    }
    Ok(())
}
