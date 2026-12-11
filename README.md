# Librarian

Librarian is a terminal program that turns source documents into Markdown. It runs on the user's own machine. This branch, `codex/rust-foundation`, holds the program as rebuilt in Rust. The program version is 0.1.0. It is a development build and has not been released.

## Functions

| Function | Description |
| --- | --- |
| Parse | Reads a PDF and writes a Markdown file and a JSON file of typed layout blocks. Local. No model is called. Scanned pages are read on request, by a local OCR engine |
| Clean | Queues source documents, copyedits them with a language model through a configured provider, classifies them, and publishes Markdown. Three pipelines exist. The fast pipeline, which a new configuration uses, reads a PDF with the parser, cuts the text into sections at its headings, and has the model repair each section with edit commands that the program carries out; each section is then checked and repaired until the model confirms it. The editorial pipeline renders every page to an image and reads it with OCR and the model. The archival pipeline is kept so that older jobs can resume |
| Search | Find a published passage, read its accepted text and inspect its source in the retained original |

Both Parse and Clean are available from the command line and from the terminal interface. There is no graphical interface.

## Documents

| Document | Contents |
| --- | --- |
| [docs/RUST_FOUNDATION.md](docs/RUST_FOUNDATION.md) | The terminal reference: installation, Setup, every screen and key, every command and option, every configuration key, the pipelines, the limits |
| [docs/PARSING_FOUNDATION.md](docs/PARSING_FOUNDATION.md) | The PDF parser: output format, method, measurements, limits |
| [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) | Bundled engines, models and fonts, with versions and licenses |
| [AGENTS.md](AGENTS.md) | Rules for work on this branch |
| [docs/EDITORIAL_PIPELINE.md](docs/EDITORIAL_PIPELINE.md) | The owner's approved contract for the editorial pipeline, and the dated work log |
| [docs/IMPLEMENTATION_PROGRESS.md](docs/IMPLEMENTATION_PROGRESS.md) | Dated ledger of the first terminal implementation. Historical |
| [docs/TERMINAL_REBUILD.md](docs/TERMINAL_REBUILD.md) | Design notes written before the rebuild. Historical. Not a description of the program |

The repository also holds the earlier Python and Swift application, version 1.10.3, under `src/`, `apps/` and `tests/`. It is kept for reference. The workflow "CI" checks it when its files change, and the workflow "Mac App" builds the Swift application when a pull request changes it. Its documents are [docs/LEGACY_README.md](docs/LEGACY_README.md), `docs/API.md`, `docs/ARCHITECTURE.md`, `docs/DEPLOYMENT.md`, `docs/OPERATIONS.md`, `docs/OKF.md` and `docs/EDITORIAL_EVALUATION.md`. The commands and settings they name are not those of the Rust program.

## Installation

Native packages for Apple Silicon macOS, Intel macOS, Windows x64 and Linux x64 are produced by the workflow [Librarian terminal builds](https://github.com/nampara-ai/librarian/actions/workflows/rust-foundation.yml). Download the artifact for the platform, unpack it, and keep the program beside its `engines` folder. Run `./librarian`, or `.\librarian.exe` on Windows.

To build from source:

```sh
cargo build --release --locked -p librarian-cli
./target/release/librarian
```

A source build carries no engines. The terminal interface downloads and verifies an engine when it is first needed; from the command line, `librarian engines install` does. LibreOffice, which is needed for office documents, must be installed separately or named in `processing.office_renderer`.

## First use

Run `librarian`. The first start shows a welcome screen with two choices, "Guided start (recommended)" and "Skip — go to Home". Both ask for a workspace folder first. The guided start then connects an AI provider, cleans a document you choose and shows the result, explaining each screen on the way; it asks only for an API key, the document and the folder for the result. It can be ended at any step and taken again with **g** on Home. With "Skip", Home is shown at once. Press **e** to extract documents into the searchable library locally. Press **a** for a PDF’s Markdown and layout map. Parsing needs no account, no key and no payment. If the program was built from source, the PDF engine is downloaded and verified the first time it is needed.

Cleaning documents with AI needs a provider, a key and a model. Librarian asks for them when such work is first queued or started, or from Setup (**f**). When it asks, it proposes Cerebras, which is fast, chooses its model, and asks only for the key. Connecting a provider includes one test request that the provider bills, unless a recorded check still covers the provider, endpoint, key and model. The request sends a small built-in image. With the fast pipeline and image reading off it sends a built-in sentence and no image, and a model that accepts no images can then be used. The request is not repeated for other changes, with one exception: after a check that sent no image, turning image reading on or choosing another pipeline requires a new check.

From the command line, without the terminal interface:

```sh
librarian parse document.pdf -o results --create-output
```

With a source build, run `librarian engines install` once before the first `parse` from the command line.

## Home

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
| w | Watch a document live; when it has finished, its result screen |
| p, r, c | Pause, resume or run again, cancel the selected document |
| Up, Down | Move within a pane |
| Tab, Shift+Tab, Left, Right | Switch between the actions pane and the documents pane |
| Enter, Space | Run the action, or open the menu of the document |
| Esc | Close the terminal interface. A running worker continues |
| Ctrl+S | Save drafts, pause all work in the workspace, and exit |

On Unix the dashboard exits when its terminal disconnects. Background queue workers continue.

## Commands

```sh
librarian parse document.pdf -o results --create-output
librarian parse folder -o results --create-output --recursive
librarian parse scan.pdf -o results --ocr
librarian clean source-folder -o finished --create-output --recursive
librarian run
librarian status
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

The complete list is in section 6 of the [terminal reference](docs/RUST_FOUNDATION.md).

## Properties

- A source file is never modified. When a job first runs, a copy of its source is stored in the workspace.
- A published file is never replaced. Retried PDF parses complete a missing companion file when the existing result matches. Originals retained on external drives are checked by digest before reuse.
- An API key is stored in the system credential store, or held for the session only. A key held for the session only is asked for again after a restart, without a billed request. It is not written to the configuration file, job records, logs or command-line arguments. It is stored only when Setup is saved; leaving Setup earlier leaves the configuration and the stored keys unchanged.
- Work is recorded in a local database as it is done. An interrupted job resumes from its last checkpoint.
- A job keeps the configuration it was queued with. Changing Setup does not alter queued jobs.
- Request, token and cost ceilings apply to each job. A job that reaches a ceiling stops and keeps its work. Its ceiling can then be raised, with explicit authorization, and the job continues from its checkpoint. What was used is not reset, and each change is recorded.

## Limits

- The parser reads PDF files only. It reads raster regions on scanned and mixed pages on request, with `parse --ocr`, with the box "Read scanned pages with local OCR" of the Parse form, and in the fast pipeline of Clean when `processing.ocr` is `paddle` or `tesseract`. The reading is done by a local OCR engine, which must be installed: the bundled engine, or Tesseract. The route names unread regions. Fast local extraction of JPEG and PNG uses the same engine selection and keeps the original image bytes, positioned words and table cells.
- The fast pipeline includes PDF illustrations as local images. Its copyeditor reads the reconstructed text. Use the editorial pipeline with image reading enabled when the words in scanned diagrams need to be described in the text. Of the office formats it reads only `docx`. The editorial pipeline reads the others.
- A section of the fast pipeline that its checks do not confirm is published as the last round left it, and the document is marked for review.
- The editorial and archival pipelines do not use the parser.
- A status of `complete` records that processing reached its end. It does not state that the published text is correct.
- Section 9.9 of the [terminal reference](docs/RUST_FOUNDATION.md) records paid editing trials on damaged public-domain text and a short spoken example. The [parsing reference](docs/PARSING_FOUNDATION.md) records an independent cell-by-cell check of a published USDA report. Personal documents remain outside those trials.

For a dictated transcript saved as ordinary text, use `librarian clean talk.txt --transcript -o editions --create-output`. SRT and WebVTT files already identify themselves as speech. General documents keep the standard copyedit.

## Checking a change

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
```

A change to the PDF parser must also be measured as described in section 8 of the [parsing reference](docs/PARSING_FOUNDATION.md).
