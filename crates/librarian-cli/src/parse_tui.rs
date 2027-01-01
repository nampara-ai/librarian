use crate::parse_cmd::history;
use crate::{OcrEffort, parse_cmd, ui};
use anyhow::{Context, Result};
use librarian_core::layout::RenderOptions;
use librarian_native::profile;
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Draft {
    source: String,
    destination: String,
    recursive: bool,
    furniture: bool,
    plain: bool,
    words: bool,
    ocr: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    ocr_effort: Option<OcrEffort>,
    #[serde(skip_serializing_if = "Option::is_none")]
    packs: Option<librarian_core::studio::TesseractLanguages>,
    structure: bool,
    field: usize,
}

/// One line describing the latest parse, for Home.
pub fn latest(root: &Path) -> Option<String> {
    let last = match history::load(root) {
        Ok(past) => past.into_iter().next()?,
        Err(_) => return Some("Parse history needs attention. Open Parse for details.".into()),
    };
    Some(format!(
        "Last parse: {} file(s){}, {} pages in {:.1} s · {}",
        last.files.len(),
        limitations(&last),
        last.pages(),
        last.seconds,
        last.destination
            .as_ref()
            .map(|d| d.display().to_string())
            .unwrap_or_default()
    ))
}

// A saved form from before the effort selector has only the OCR switch.
// It used the standard reader whenever that switch was on.
impl Draft {
    fn effort(&self) -> Option<OcrEffort> {
        self.ocr
            .then_some(self.ocr_effort.unwrap_or(OcrEffort::Standard))
    }
}

const READERS: [(Option<OcrEffort>, &str); 7] = [
    (None, "Off"),
    (Some(OcrEffort::Standard), "Standard"),
    (Some(OcrEffort::Selective), "Selective"),
    (Some(OcrEffort::Multilingual), "Multilingual"),
    (Some(OcrEffort::Careful), "Careful"),
    (Some(OcrEffort::Tesseract), "Tesseract"),
    (Some(OcrEffort::ScanLayers), "Scan layers"),
];

fn reader_index(draft: &Draft) -> usize {
    READERS
        .iter()
        .position(|(effort, _)| *effort == draft.effort())
        .unwrap_or(0)
}

fn choose_reader(terminal: &mut ratatui::DefaultTerminal, draft: &mut Draft) -> Result<()> {
    let notes = [
        "Use existing text only",
        "Read scanned pages and images",
        "Check noisy text layers and large unread areas",
        "Selective plus installed script readers",
        "Check difficult lines with a local vision model",
        "Choose installed language packs in reading order",
        "Reread visible scans with invisible text layers",
    ];
    let labels = READERS
        .iter()
        .zip(notes)
        .map(|((_, name), note)| format!("{name:<13} {note}"))
        .collect::<Vec<_>>();
    if let Some(i) = ui::choose(
        terminal,
        "Local OCR",
        "Multilingual needs Paddle, Tesseract, osd and a script pack.\nCareful needs Paddle, the vision files and llama-server.\nKeep installed readers fixed until the batch finishes.\nEsc keeps the current choice. No files are installed here.",
        &labels,
        reader_index(draft),
    )? {
        let effort = READERS[i].0;
        if effort == Some(OcrEffort::Tesseract) {
            let Some(packs) = ui::choose_packs(terminal, draft.packs)? else {
                return Ok(());
            };
            draft.packs = Some(packs);
        }
        draft.ocr = effort.is_some();
        draft.ocr_effort = effort;
    }
    Ok(())
}

fn prepare(
    terminal: &mut ratatui::DefaultTerminal,
    root: &Path,
    draft: &Draft,
    language: Option<&str>,
) -> Result<bool> {
    use librarian_native::assets;
    let engines = root.join("engines");
    if draft.effort() == Some(OcrEffort::Careful)
        && !assets::missing(&engines, assets::CAREFUL).is_empty()
    {
        ui::notice(
            terminal,
            "Careful OCR needs the local vision model",
            "Install the vision files with librarian engines install --careful on a connected machine, or import a prepared engine folder. Choose another OCR mode to continue without them.",
        )?;
        return Ok(false);
    }
    crate::onboarding::ensure_engines(
        terminal,
        root,
        &needed(draft, language),
        crate::onboarding::EngineUse::Parse,
    )
}

fn needed(draft: &Draft, language: Option<&str>) -> Vec<&'static str> {
    use librarian_native::{assets, ocr};
    let mut folders = assets::PDF.to_vec();
    if matches!(
        draft.effort(),
        Some(OcrEffort::Multilingual | OcrEffort::Careful)
    ) || (draft.effort() != Some(OcrEffort::Tesseract)
        && language.is_some_and(|configured| {
            ocr::tesseract_languages()
                .and_then(|installed| ocr::tesseract_language(configured, &installed))
                .is_err()
        }))
    {
        folders = assets::ALL.to_vec();
    }
    if draft.structure {
        folders.extend(assets::STRUCTURE);
        folders.sort_unstable();
        folders.dedup();
    }
    folders
}

fn limitations(outcome: &parse_cmd::Outcome) -> String {
    match outcome.degraded() {
        0 => String::new(),
        n => format!(" · {n} degraded"),
    }
}

fn describe(outcome: &parse_cmd::Outcome) -> String {
    let total = outcome.files.len() + outcome.failures.len();
    let mut text = format!(
        "Parsed {} of {total} file(s){} · {} pages · {:.1} s · on this computer\n\n",
        outcome.files.len(),
        limitations(outcome),
        outcome.pages(),
        outcome.seconds
    );
    if let Some(message) = &outcome.reader_notice {
        text.push_str(&format!("{message}\n\n"));
    }
    if !outcome.files.is_empty() {
        text.push_str(&format!(
            "Blocks found\n  {}\n\n",
            parse_cmd::counts(&outcome.roles())
        ));
        text.push_str(&format!(
            "Pages by next step\n  {}\n\n",
            parse_cmd::routing_words(&outcome.routing())
        ));
    }
    if let Some(folder) = &outcome.destination {
        text.push_str(&format!("Results folder\n  {}\n", folder.display()));
    }
    let kept = outcome.files.iter().filter(|file| file.kept).count();
    if kept > 0 {
        text.push_str(&format!(
            "\n{kept} file(s) had been parsed before and were left as they are.\n"
        ));
    }
    if !outcome.others.is_empty() {
        let count: usize = outcome.others.values().sum();
        text.push_str(&format!(
            "\n{count} file(s) of other kinds were not read.\n"
        ));
    }
    let noted: Vec<_> = outcome
        .files
        .iter()
        .filter_map(|file| Some((file, file.note.as_ref()?)))
        .collect();
    if !noted.is_empty() {
        text.push_str("\nParsed with a limitation\n");
        for (file, note) in noted {
            text.push_str(&format!("  {} — {note}\n", file.source.display()));
        }
    }
    if outcome.skipped > 0 {
        text.push_str(&format!(
            "\nStopped before {} file(s) were parsed.\n",
            outcome.skipped
        ));
    }
    if !outcome.failures.is_empty() {
        text.push_str("\nCould not parse\n");
        for (source, error) in &outcome.failures {
            text.push_str(&format!("  {} — {error}\n", source.display()));
        }
    }
    if !outcome.files.is_empty() {
        text.push_str("\nSelect a file to read its Markdown.");
    }
    text
}

/// Where the results screen sends the user next.
enum Next {
    /// "Parse something else": the form, focused on the source.
    Again,
    /// "Back to Home".
    Home,
    /// Esc.
    Back,
}

// Hash the actual bytes we will display and stream the rest of the same
// handle into the digest. Reopening the path after a check can show other bytes.
fn preview(path: &Path, expected: Option<&str>) -> Result<String> {
    const LIMIT: u64 = 128 * 1024;
    let expected = expected
        .context("No Markdown digest was recorded. Parse the original again to enable preview.")?;
    let mut file = history::regular_file(path)?;
    let mut bytes = Vec::new();
    file.by_ref().take(LIMIT + 1).read_to_end(&mut bytes)?;
    let mut hash = blake3::Hasher::new();
    hash.update(&bytes);
    hash.update_reader(&mut file)?;
    anyhow::ensure!(
        hash.finalize().to_hex().as_str() == expected,
        "The Markdown file has changed. Open it in a local editor or export a new copy."
    );
    let more = bytes.len() > LIMIT as usize;
    bytes.truncate(LIMIT as usize);
    let mut body = String::from_utf8_lossy(&bytes).into_owned();
    if more {
        body.push_str("\n\n[Preview limited to 128 KiB. Open the file for the rest.]");
    }
    Ok(body)
}

/// Show an outcome; Enter on a file previews its Markdown.
fn results(
    terminal: &mut ratatui::DefaultTerminal,
    title: &str,
    outcome: &parse_cmd::Outcome,
) -> Result<Next> {
    // Keep review cues outside the verified Markdown. A long batch gets
    // one marker per affected file and the actual reasons in its preview.
    let checks: Vec<_> = outcome.files.iter().map(|f| f.appearance_note()).collect();
    let mut description = describe(outcome);
    let count = checks.iter().flatten().count();
    if count > 0 {
        description.push_str(&format!(
            "\nCheck the original for {count} marked file(s). Open a preview for details."
        ));
    }
    let mut selected = 0;
    loop {
        let mut labels: Vec<String> = outcome
            .files
            .iter()
            .zip(&checks)
            .map(|(file, check)| {
                format!(
                    "{}{}  ·  {} page{}  ·  {}{:.0} ms",
                    if check.is_some() { "[Check] " } else { "" },
                    file.markdown
                        .as_ref()
                        .unwrap_or(&file.source)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy(),
                    file.pages,
                    if file.pages == 1 { "" } else { "s" },
                    if file.kept {
                        "verified and reused in "
                    } else {
                        ""
                    },
                    file.total_ms
                )
            })
            .collect();
        let files = labels.len();
        labels.push("Parse something else".into());
        labels.push("Back to Home".into());
        let Some(choice) = ui::choose(terminal, title, &description, &labels, selected)? else {
            return Ok(Next::Back);
        };
        selected = choice;
        if choice == files {
            return Ok(Next::Again);
        }
        if choice > files {
            return Ok(Next::Home);
        }
        let Some(path) = &outcome.files[choice].markdown else {
            continue;
        };
        let body = match preview(path, outcome.files[choice].markdown_blake3.as_deref()) {
            Ok(body) => body,
            Err(error) => {
                ui::notice(terminal, "Preview unavailable", &format!("{error:#}"))?;
                continue;
            }
        };
        let preview = match &checks[choice] {
            Some(check) => format!("Check the original\n{check}\n\nMarkdown preview\n\n{body}"),
            None => body,
        };
        ui::notice(terminal, &path.display().to_string(), &preview)?;
    }
}

/// Returns a status line for Home when something was parsed.
pub fn run(
    terminal: &mut ratatui::DefaultTerminal,
    root: &Path,
    config_path: &Path,
) -> Result<Option<String>> {
    let draft_path = root.join("parse-draft.json");
    let mut draft: Draft = std::fs::read(&draft_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut message = None;
    loop {
        profile::write_json(&draft_path, &draft)?;
        let check = |on: bool| if on { "[x]" } else { "[ ]" };
        let past = history::load(root);
        let fields = vec![
            format!(
                "1  Source        {}",
                if draft.source.is_empty() {
                    "Select a document or a folder of documents"
                } else {
                    &draft.source
                }
            ),
            format!(
                "2  Destination   {}",
                if draft.destination.is_empty() {
                    "Select or create a folder for the results"
                } else {
                    &draft.destination
                }
            ),
            format!("   {} Include subfolders", check(draft.recursive)),
            format!(
                "   {} Keep headers, footers and page numbers",
                check(draft.furniture)
            ),
            format!(
                "   {} Plain text: no bold, italic or link markup",
                check(draft.plain)
            ),
            format!(
                "   {} Include word positions in the JSON",
                check(draft.words)
            ),
            format!(
                "   Local OCR     {}    ·  Choose reader",
                match (draft.effort(), draft.packs) {
                    (Some(OcrEffort::Tesseract), Some(packs)) =>
                        format!("Tesseract · {}", packs.as_str()),
                    _ => READERS[reader_index(&draft)].1.to_owned(),
                }
            ),
            format!(
                "   {} Find tables and headings with local models (slower)",
                check(draft.structure)
            ),
            "3  Parse now".into(),
            match &past {
                Ok(past) => format!("   Earlier results ({})", past.len()),
                Err(_) => "   Earlier results (unavailable)".into(),
            },
        ];
        let Some(index) = ui::path_form(
            terminal,
            "Parse PDFs",
            "Files stay local. Missing engine downloads require your confirmation.\n\
             PDFs, images, Word, PowerPoint, Excel, OpenDocument, web pages, books and mail\n\
             become Markdown plus a JSON file of typed blocks: headings, lists, tables.\n\
             Existing files are never replaced. Esc returns Home with this form saved.",
            &fields,
            draft.field,
        )?
        else {
            return Ok(message);
        };
        draft.field = index % fields.len();
        if index >= fields.len() {
            // `e` on a path field: type the path.
            let destination = draft.field == 1;
            let current = if destination {
                &draft.destination
            } else {
                &draft.source
            };
            if let Some(path) = ui::input(
                terminal,
                if destination {
                    "Destination folder"
                } else {
                    "Source document or folder"
                },
                "Enter a path. ~ expands to your home folder. Spaces are preserved.",
                current,
                false,
            )? {
                if destination {
                    draft.destination = path.to_string();
                } else {
                    draft.source = path.to_string();
                }
            }
            continue;
        }
        match index {
            0 | 1 => {
                let destination = index == 1;
                let current = if destination {
                    &draft.destination
                } else {
                    &draft.source
                };
                let start = if current.is_empty() {
                    std::env::current_dir()?
                } else {
                    crate::setup::expand_path(current)
                };
                if let Some(chosen) = ui::browse_field(terminal, &start, destination)? {
                    if destination {
                        draft.destination = chosen;
                    } else {
                        draft.source = chosen;
                        draft.field = 1;
                    }
                }
            }
            2 => draft.recursive = !draft.recursive,
            3 => draft.furniture = !draft.furniture,
            4 => draft.plain = !draft.plain,
            5 => draft.words = !draft.words,
            6 => choose_reader(terminal, &mut draft)?,
            7 => draft.structure = !draft.structure,
            8 => {
                if draft.source.is_empty() || draft.destination.is_empty() {
                    ui::notice(
                        terminal,
                        "Two things are still needed",
                        "Choose a source (step 1) and a destination (step 2) first.",
                    )?;
                    draft.field = usize::from(!draft.source.is_empty());
                    continue;
                }
                let source = crate::setup::expand_path(&draft.source);
                let destination = crate::setup::expand_path(&draft.destination);
                let selection = if source.is_dir() {
                    let (folder, recursive, output) =
                        (source.clone(), draft.recursive, destination.clone());
                    match ui::inspect(
                        terminal,
                        "Checking the source folder",
                        "Looking for supported files. No engines will be installed during this check.",
                        move |cancel| {
                            parse_cmd::Selection::folder(&folder, recursive, &output, &cancel)
                        },
                    ) {
                        Ok(Some(found)) => found,
                        Ok(None) => continue,
                        Err(error) if error.is::<ui::SaveExit>() => return Err(error),
                        Err(error) => {
                            ui::notice(terminal, "Check the folders", &format!("{error:#}"))?;
                            continue;
                        }
                    }
                } else {
                    parse_cmd::Selection::Files(vec![source.clone()])
                };
                let visual = selection.needs_reader();
                let effort = draft.effort().filter(|_| visual);
                // Use the same configuration as Setup, including --config. Missing
                // config files have defaults. Invalid ones must not switch languages.
                let language = if effort.is_some() {
                    let setting = if effort == Some(OcrEffort::Tesseract) {
                        draft
                            .packs
                            .context("Select the installed languages under Local OCR")
                            .and_then(|names| parse_cmd::installed_packs(names.as_str()))
                    } else {
                        parse_cmd::configured_language(config_path)
                    };
                    match setting {
                        Ok(language) => Some(language),
                        Err(error) => {
                            ui::notice(
                                terminal,
                                "Check the OCR settings",
                                &format!(
                                    "{error:#}\nCheck the configuration, select installed packs or choose Off under Local OCR."
                                ),
                            )?;
                            continue;
                        }
                    }
                } else {
                    None
                };
                if visual && !prepare(terminal, root, &draft, language.as_deref())? {
                    continue;
                }
                let mut options = if draft.plain {
                    RenderOptions::plain()
                } else {
                    RenderOptions::default()
                };
                options.furniture = draft.furniture;
                let (recursive, words, library) = (draft.recursive, draft.words, root.to_owned());

                let structure = draft
                    .structure
                    .then_some(librarian_native::parse::Scope::Every);
                // A failed or cancelled attempt must not redisplay the
                // preceding run's completion message.
                message = None;
                let record = root.to_owned();
                let outcome = ui::task(
                    terminal,
                    "Parsing",
                    "Reading the documents on this computer. Nothing is sent anywhere.",
                    move |updates, cancel| {
                        let request = parse_cmd::Request {
                            root: &library,
                            source: &source,
                            output: Some(&destination),
                            create_output: true,
                            recursive,
                            options,
                            words,
                            ocr: language.as_deref(),
                            tesseract: effort == Some(OcrEffort::Tesseract),
                            selective: matches!(
                                effort,
                                Some(OcrEffort::Selective | OcrEffort::Multilingual)
                            ),
                            multilingual: effort == Some(OcrEffort::Multilingual),
                            scan_layers: effort == Some(OcrEffort::ScanLayers),
                            server: None,
                            careful: parse_cmd::Careful {
                                lines: effort == Some(OcrEffort::Careful),
                                tables: false,
                            },
                            structure,
                            pdfium: None,
                            json: false,
                            jobs: None,
                            worker_memory: None,
                            patience: parse_cmd::PATIENCE,
                            replace: false,
                            stop: Some(cancel.as_ref()),
                        };
                        let outcome = parse_cmd::execute_selected(
                            &request,
                            Some(selection),
                            |line| {
                                let _ = updates.send(line.to_owned());
                            },
                            |_| {},
                        )?;
                        // Recorded here, by the worker, so that files already
                        // written stay listed even if this screen is left.
                        let saved = history::remember(&record, &outcome);
                        Ok((outcome, saved))
                    },
                );
                let (outcome, mut saved) = match outcome {
                    Ok(Some(outcome)) => outcome,
                    Ok(None) => continue,
                    Err(error) if error.is::<ui::SaveExit>() => return Err(error),
                    Err(error) => {
                        ui::notice(terminal, "Parse needs attention", &format!("{error:#}"))?;
                        continue;
                    }
                };
                while let Err(ref error) = saved {
                    let choice = ui::choose(
                        terminal,
                        "Could not save parse history",
                        &format!(
                            "The run finished. Review its results now or retry saving the history without parsing again. {error:#}"
                        ),
                        &["View results".into(), "Retry saving history".into()],
                        0,
                    )?;
                    if choice != Some(1) {
                        break;
                    }
                    saved = history::remember(root, &outcome);
                }
                let warning = if saved.is_err() {
                    "History not saved. "
                } else {
                    ""
                };
                message = Some(format!(
                    "{warning}Parsed {} file(s){}, {} pages in {:.1} s. Results in {}",
                    outcome.files.len(),
                    limitations(&outcome),
                    outcome.pages(),
                    outcome.seconds,
                    draft.destination
                ));
                match results(terminal, "Parse results", &outcome)? {
                    Next::Again => draft.field = 0,
                    Next::Home | Next::Back => return Ok(message),
                }
            }
            9 => {
                let past = match past {
                    Ok(past) => past,
                    Err(error) => {
                        ui::notice(terminal, "Parse history unavailable", &format!("{error:#}"))?;
                        continue;
                    }
                };
                if past.is_empty() {
                    ui::notice(
                        terminal,
                        "No earlier results",
                        "Nothing has been parsed in this workspace yet.",
                    )?;
                    continue;
                }
                let labels: Vec<String> = past
                    .iter()
                    .map(|o| {
                        format!(
                            "{} file(s){} · {} pages · {}",
                            o.files.len(),
                            limitations(o),
                            o.pages(),
                            o.destination
                                .as_ref()
                                .map(|d| d.display().to_string())
                                .unwrap_or_default()
                        )
                    })
                    .collect();
                if let Some(choice) = ui::choose(
                    terminal,
                    "Earlier results",
                    "Most recent first. Enter opens a result.",
                    &labels,
                    0,
                )? {
                    match results(terminal, "Earlier result", &past[choice])? {
                        Next::Again => draft.field = 0,
                        Next::Home => return Ok(message),
                        Next::Back => {}
                    }
                }
            }
            _ => {}
        }
    }
}
