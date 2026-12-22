# Librarian

Librarian turns documents into searchable Markdown editions on your computer. Open a library in the Mac app, a local browser, a private Cursive Portal or the terminal. All four use the same Rust program, workspace, queue and source records. Version 0.1.0 is a development build.

## Functions

| Function | Description |
| --- | --- |
| Extract locally | Keep the original, publish Markdown and index the edition for search. This uses no provider |
| PDF layout | Read a PDF locally and write Markdown and a JSON layout map. Local OCR is optional. This creates no library entry |
| Clean with AI | Use the saved provider and processing settings to edit, classify or read images. Provider requests can cost money. New configurations use the fast pipeline |
| Search | Find a published passage, read its accepted text and inspect its source in the retained original |
| Export | Write a finished edition as Markdown, plain text or an Open Knowledge Format directory |

## Documents

| Document | Contents |
| --- | --- |
| [docs/RUST_FOUNDATION.md](docs/RUST_FOUNDATION.md) | Installation, the graphical and terminal interfaces, Setup, commands, settings, pipelines and limits |
| [docs/PARSING_FOUNDATION.md](docs/PARSING_FOUNDATION.md) | PDF layout files, method, measurements and limits |
| [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) | Bundled engines, models and fonts, with versions and licenses |
| [AGENTS.md](AGENTS.md) | Rules for work on this branch |
| [docs/EDITORIAL_PIPELINE.md](docs/EDITORIAL_PIPELINE.md) | The owner's approved contract for the editorial pipeline, and the dated work log |
| [docs/IMPLEMENTATION_PROGRESS.md](docs/IMPLEMENTATION_PROGRESS.md) | Dated ledger of the first terminal implementation. Historical |
| [docs/TERMINAL_REBUILD.md](docs/TERMINAL_REBUILD.md) | Design notes written before the rebuild. Historical. Not a description of the program |

The earlier Python and Swift application, version 1.10.3, remains under `src/`, `apps/macos/` and `tests/`. The workflows "CI" and "Mac App" cover that application. Its documents are [docs/LEGACY_README.md](docs/LEGACY_README.md), `docs/API.md`, `docs/ARCHITECTURE.md`, `docs/DEPLOYMENT.md`, `docs/OPERATIONS.md`, `docs/OKF.md` and `docs/EDITORIAL_EVALUATION.md`. The current Mac app lives in `apps/librarian-desk/`.

## Installation

The [Librarian terminal builds](https://github.com/nampara-ai/librarian/actions/workflows/rust-foundation.yml) workflow targets macOS on Apple Silicon and Intel, Windows x64 and Linux x64. Use a build that includes `gui`. Unpack the matching archive and keep the executable beside its `engines` folder. In the examples below, use `./librarian` on macOS or Linux and `.\librarian.exe` on Windows when running from that folder.

To build the Rust program from source, run the following commands in the repository.

```sh
cargo build --release --locked -p librarian-cli
./target/release/librarian gui
```

A source build carries no engines. For PDF and OCR support, run `librarian --library "/absolute/path/to/library" engines install` once and launch that trusted workspace with the same `--library` option. The graphical interface never downloads engines. The terminal interface can install missing PDF and OCR engines on first use. Rendering Office pages also needs LibreOffice.

### Open the graphical interface

**Mac app.** Open `Librarian.app` on macOS 13 or later. It runs independently and uses a private connection to the Rust executable inside the app. The local packaging instructions in [section 12.1](docs/RUST_FOUNDATION.md#121-build-the-mac-app) produce an app for the build Mac's architecture. The app is ad hoc signed for local use. It has no Apple notarization.

**Browser or Cursive Portal.** Run `librarian gui` in a private interactive terminal. Open the exact `http://127.0.0.1:PORT/` address it prints as a page in your browser or a private Portal on that computer. Enter the eight digits in the page within five minutes. The paired page can read files, write outputs and start jobs with your permissions. Keep the code and terminal private. Press Return in the terminal for a new code and to revoke the old page. Press Ctrl+C there to stop sharing.

### Make a searchable edition

1. Select **Choose a library**, then choose a folder. For a new workspace, check **Create a new library here if needed**. The choice applies to this window. In a browser, enter full paths on the computer running Librarian. The Mac app also supports file panels and a single dropped file or folder.
2. Select **Import**, choose a source and an output folder, and leave **Extract locally** selected. Use **Options** to include subfolders. Select **Review files**, check the list and destination, then **Extract locally**. **Queue only** saves the jobs for later.
3. Follow progress in **Queue**. A graphical run processes only the reviewed jobs. Started batches continue after you close the app or stop sharing. Use **Pause** or **Cancel job** on each job you want to stop. A general terminal worker can process every queued job, including earlier AI work.
4. Open the edition in **Library** or search for a phrase. Select a passage or table cell to inspect its source. **Edition details** offers **Verify original** and **Published Markdown**. **Export** writes a separate copy.

Use **PDF layout** for a PDF's Markdown and layout JSON. This run stays with the host process. **Stop after this PDF** keeps completed files. See the [PDF reference](docs/PARSING_FOUNDATION.md) for the page and cell records.

For **Clean with AI**, first use terminal Setup with a workspace you trust. Launch `librarian --library "/absolute/path/to/library" gui` or open the active profile. Other folders opened in the window support local work with bundled engines. Review the provider, server address, content and per-job ceilings before authorizing either queueing or running AI work. [Section 2.3](docs/RUST_FOUNDATION.md#23-graphical-interface) covers pairing, provider checks, saved jobs and limits.

## First use in the terminal

Run `librarian`. At the first start, **Guided start** and **Skip — go to Home** both ask for a workspace folder. The guided tour connects an AI provider, cleans a document you choose and shows the result. You can end the tour at any step and restart it with **g** on Home. Choose **Skip** to reach Home directly. Press **e** for local extraction into the searchable library or **a** for a PDF’s Markdown and layout map. Parsing needs no account, key or payment.

When AI work needs a provider, the terminal interface offers Setup. You can also press **f** on Home. The quick path offers Cerebras. Verification sends a small built-in image or, for the fast pipeline with image reading off, a built-in sentence. The provider can charge for this check. Librarian reuses a recorded check while it covers the selected provider, endpoint, key, model and response format. Turning on image reading or leaving the fast pipeline after a text-only check requires a new check.

To parse one PDF from the command line, use this command.

```sh
librarian parse document.pdf -o results --create-output
```

With a source build, run `librarian engines install` once before the first `parse` from the command line.

## Terminal Home

| Key | Action |
| --- | --- |
| n | Clean documents with AI |
| e | Extract to the library. Open the same import form with local extraction selected. |
| a | Parse PDFs now |
| q | Start the queue |
| s | Search the library |
| f | Setup |
| g | Guided tour |
| h | Help |
| w | Watch a document live or open its result after completion |
| p, r, c | Pause, resume or run again, cancel the selected document |
| Up, Down | Move within a pane |
| Tab, Shift+Tab, Left, Right | Switch between the actions pane and the documents pane |
| Enter, Space | Run the action, or open the menu of the document |
| Esc | Close the terminal interface. A running worker continues |
| Ctrl+S | Save drafts, pause all work in the workspace, and exit |

On Unix the dashboard exits when its terminal disconnects. Background queue workers continue.

## Commands

Each line is a separate example. Check the queue before starting a general worker. `clean --extract-only` disables provider use for the new jobs. A general worker also picks up older jobs with their saved settings. Use **Extract locally** in the graphical interface for a run limited to the reviewed files.

```sh
librarian gui
librarian status
librarian parse document.pdf -o results --create-output
librarian parse folder -o results --create-output --recursive
librarian parse scan.pdf -o results --ocr
librarian clean chapter.txt -o finished --create-output --extract-only --queue-only
librarian clean source-folder -o finished --create-output --recursive
librarian run
librarian show 12
librarian print 12
librarian changes 12
librarian search 'a phrase'
librarian passage 12 0 --json
librarian passage 12 0 --find 17.5 --cell-image 0 --open-image
librarian export 12 -o other-folder --create-output
librarian export 12 -o other-folder --format txt
librarian export 12 -o other-folder --format okf --json
librarian budget 12 --max-requests 20000 --resume --start
librarian doctor
librarian --help
```

**Export this edition** in the document menu writes the same three formats as `export`. Markdown uses the current presentation settings. Plain text reads the accepted body, labels table values, and includes linked notes at first reference. An Open Knowledge Format (OKF) v0.1 directory contains a linked index, a concept with edition metadata and the images it references. Repeating the same export reuses the matching result. Export uses the existing job and makes no model requests.

Search reports the job and zero-based block for each hit. In the terminal, press Enter on a hit to read the passage, **s** for its source, **f** to locate another quotation or value in the passage and **o** to open the retained original. On the source screen, **i** opens a recorded page, region or matching table cell. On the command line, `passage JOB BLOCK --source-image N` produces the image of source N. `--find TEXT --cell-image N` produces an image of matching cell N. Add `--open-image` to view the image, or use `--open-original` to open the complete original. A passage with no recorded source coordinates gives the retained file path. Before opening a retained original, Librarian checks its BLAKE3 digest. If the recorded copy is damaged, re-importing the intact source keeps the damaged file and supplies a verified replacement for earlier editions.

The complete list is in section 6 of the [Librarian reference](docs/RUST_FOUNDATION.md).

## Properties

- A source file is never modified. When a job first runs, a copy of its source is stored in the workspace.
- A published file is never replaced. Retried PDF parses complete a missing companion file when the existing result matches. Originals retained on external drives are checked by digest before reuse.
- Terminal Setup can save a key in the system credential store or keep it in the current process. The graphical interface cannot use a session key held by another process. Keys stay out of ordinary configuration, job records, logs and command-line arguments.
- Work is recorded in a local database as it is done. An interrupted job resumes from its last checkpoint.
- A job keeps the configuration it was queued with. Changing Setup does not alter queued jobs.
- Request, token and cost ceilings apply to each job. A job that reaches a ceiling stops and keeps its work. Its ceiling can then be raised, with explicit authorization, and the job continues from its checkpoint. What was used is not reset, and each change is recorded.

## Limits

- The parser reads PDF files only. It reads raster regions on scanned and mixed pages on request, with `parse --ocr`, with the box "Read scanned pages with local OCR" of the Parse form, and in the fast pipeline of Clean when `processing.ocr` is `paddle` or `tesseract`. The reading is done by a local OCR engine, which must be installed: the bundled engine, or Tesseract. The route names unread regions. Fast local extraction of JPEG and PNG uses the same engine selection and keeps the original image bytes, positioned words and table cells.
- The fast pipeline includes PDF illustrations as local images. Its copyeditor reads the reconstructed text. Use the editorial pipeline with image reading enabled when the words in scanned diagrams need to be described in the text. Of the office formats it reads only `docx`. The editorial pipeline reads the others.
- A section of the fast pipeline that its checks do not confirm is published as the last round left it, and the document is marked for review.
- The editorial and archival pipelines do not use the parser.
- A status of `complete` records that processing reached its end. It does not state that the published text is correct.
- Section 9.9 of the [Librarian reference](docs/RUST_FOUNDATION.md) records paid editing trials on damaged public-domain text and a short spoken example. The [parsing reference](docs/PARSING_FOUNDATION.md) records an independent cell-by-cell check of a published USDA report. Those trials do not cover the new graphical interface with personal documents.

For a dictated transcript saved as ordinary text, use `librarian clean talk.txt --transcript -o editions --create-output`. SRT and WebVTT files already identify themselves as speech. General documents keep the standard copyedit.

## Checking a change

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
```

A change to the PDF parser must also be measured as described in section 8 of the [parsing reference](docs/PARSING_FOUNDATION.md).
