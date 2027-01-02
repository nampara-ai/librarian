# Librarian reference

**Linked continuations.** In a flush-left table with separate keys and short fields, a final line can fall into the next record. The parser requires two preceding lines, a matching local link and detector box, a different following link, regular spacing and a first word too wide for the previous line. It leaves dates and unsupported endings alone. Check associations against the original before using the records.

**Printed table lines.** A shared row edge can divide one native phrase. New reads can move that edge into a clear gap when one original cell alone contains the phrase and all other fields stay in place. A numeric tail requires a single shared link. Drawn dividers, conflicting cells and ambiguous text keep the boundary.

**Oriented image locations.** Keep the original image and the successful receipt from `librarian parse scan.png --words --json --ocr=standard`. Supply its exact paths and digest to `librarian locate --image scan.layout.json --source scan.png --expect-layout <digest>`. Use `librarian locate --image --schema` to see `librarian.image-locations.v1`. The original PDF command and contract stay PDF-only.

Match each one-based page number with its entry in `frames`. For TIFF, `frame_index` counts file directories from zero, including skipped thumbnails. Other formats use a single still. Apply the declared EXIF orientation once. To reproduce the display aspect, use `oriented_width` by `oriented_height × height_scale`. For TIFF files the reader also respects unequal X and Y resolutions stored as rational numbers. Reparse earlier files if their proportions differ. Skip any unread frame. For each readable frame, place boxes in its oriented preview. The origin is the top left. Divide x and width by the page width, y and height by its height, then scale by the matching oriented preview dimensions and add its offset. These are display points. The file extension alone cannot establish a pixel transform. The PDF transform is null. Do not apply these coordinates to an unrotated image or use them to redact. Keep withheld slots, unread frames and review stops visible.

**Report schemas.** Use `locate --schema`, `locate --image --schema` and `records --schema` from the reader that produced the report. They describe the JSON written by that command. A missing correction list means to use the original clipped word boxes. Empty optional lists in a table can also be absent. A missing list of reported checks cannot certify that a check ran.

**Index an editor selection.** Append `--targets` to either form of `locate`. The separate `librarian.targets.v1` response nests the ordinary report under `locations`. Check its source and layout identities before use. For every numbered page, `word_boxes[b][i]` is the clipped printed box of the slot at `blocks[b].words[i]` after registration. A run covers offsets `start..end` (end excluded) in one block. Read `document.elements[run.element]` in the matching layout. A non-null `cell` selects that index of the element's cells. Every run covers one complete unit. Hidden or withheld words never appear. A divided unit has no run and a page stop suppresses all runs. The parent location report still includes visible words that have no selection. Keep the original preview and review stops in view.

For one point add `--hit PAGE,X,Y` using a one-based page and top-left display points after undoing any zoom and offset. The CLI checks all visible word boxes including those without a run. A unique interior returns the page's run index and a zero-based offset from its start. Stop on a miss, an edge, an overlap, a stopped page or an ungrouped word. Use 64-bit coordinates and the same rule in the viewer. Treat points within `16 × 2⁻⁵² × max(page width, page height, 1)` of a box edge on either side as ambiguous to cover rounding during zoom. This is a numerical guard. If the pointer itself cannot distinguish the printed words, zoom in or decline selection. Never choose the nearest text, a neighboring number or the parent region by default. This is a read-only reference, never permission to edit or disclose. Confirm the original and use the editor's revision checks before applying a change.

A TIFF reader may hide reduced images from its displayed list. The file directory number is distinct from that list. Verify the file page sequence, orientation and dimensions in your decoder before placing a point. If a page match is ambiguous, do not draw or target it.

**Small capitals.** When an upright initial has only an ink box, native PDF extraction can retain the smaller letters as part of the same word. It checks consecutive printed characters, the same embedded font, baseline, scale and letter spacing. Two measured advances must agree with the font widths. A subset with unavailable or inconsistent widths keeps the break. A blank, clipped letter or masked boundary keeps the break. This applies to new reads and leaves saved projects alone.

**Raised references in Studio.** New native imports can show a raised reference in initial Markdown, Transcript and Reading when the same raised range survives on the original word and the unedited text. Studio does not transfer this style to a replacement cell. Check the original before treating a date, an amount and an attached reference as one number. Existing projects keep the source reading with which they were created.

**Amount locations.** Where a model assigned a printed currency symbol to its amount but left it outside the selection box, the reader can extend that one edge as far as the symbol if no neighboring content or printed divider intervenes. The amount and the original word references stay fixed.

**Rapid import.** Two independent schedules can be identified directly from their heading rules and separately aligned amounts when native geometry is present. This path keeps physical lines visible, even when several of them may describe a single entry. Verify section breaks, continuation lines, currencies and prices against the original. Studio can point out a table spanning two such schedules in a previous capture. Reopening preserves the saved grid.

**Timetables.** The parser can keep a first row of departure times with the records below it. It checks for marked times in the row and a repeated progression across at least four adjacent columns and four rows. The check changes only the header flags. It leaves the words, numbers, styles and cell positions intact. A Markdown pipe table without column labels begins with an empty heading. Inspect schedules with merged labels, midnight crossings or compact times without a.m. or p.m. markers.

**Printed rows.** A long description can wrap above its two printed amounts. In a three-column native table, the reader can regroup a run of at least four such records with consistent margins, indentation and amount positions. It preserves the original words in their columns. Check the printed page for section breaks, missing amounts and proper names.

**Side-by-side schedules.** The native reader can divide a model table along a clear gutter when each half has its own underlined headings and right-aligned amounts on independent rows. Each side keeps the printed cells, word references and row positions. Inspect each schedule against the page before relying on a price. If the repeated headings and row pattern suggest neighboring lists but the split is uncertain, records add check_parallel_schedules and withhold arithmetic checks. Studio points to the headings ("adjacent_schedules"). Reopening an old capture adds the warning where applicable and leaves its grid intact. Reparse to obtain new boundaries.

This document covers the Rust program, the Mac app, the local browser interface, terminal screens, commands, settings, pipelines and known limits. For graphical controls and pairing see section 2.3. For terminal keys see section 5. For commands see section 6. The [PDF reference](PARSING_FOUNDATION.md) describes reconstruction and measurements. [Component notices](THIRD_PARTY.md) cover the bundled engines and models.

The program version is 0.1.0. It is a development build. It has not been released.

## 1. What the program does

| Task | Result |
| --- | --- |
| Extract locally | A retained original and a searchable Markdown edition. Editing, classification and vision requests are off |
| Clean with AI | An edition processed with the configured provider and the job's saved settings. New configurations use the fast pipeline. Section 9 covers all three pipelines |
| PDF layout or Parse | A local Markdown file and JSON layout map. Local OCR is optional. This operation makes no provider requests and adds no edition to search |
| Read, search and export | Accepted text, recorded source evidence and separate Markdown, plain text or Open Knowledge Format copies |

The graphical interface and the terminal share the same library. Use terminal Setup or Change settings on the Mac for the provider, credentials and processing defaults. Terminal Setup also controls output preferences. A command without arguments opens the terminal interface.

## 2. Installation

### 2.1 Native packages

Packages are built by the workflow "Librarian terminal builds" for four targets.

| Target | Platform |
| --- | --- |
| `aarch64-apple-darwin` | macOS, Apple Silicon |
| `x86_64-apple-darwin` | macOS, Intel |
| `x86_64-pc-windows-msvc` | Windows, x64 |
| `x86_64-unknown-linux-gnu` | Linux, x64, built on Ubuntu 22.04 |

Each package contains the program, an `engines` folder, this document as `README.md`, `PARSING_FOUNDATION.md`, `THIRD_PARTY.md`, `LICENSE`, `RUST-LICENSES.txt`, a `licenses` folder, the prompt texts in `prompts/`, `Cargo.lock`, and `build.json`. The `engines` folder holds PDFium, ONNX Runtime, the two OCR models and a private LibreOffice. The Windows package also holds the Visual C++ runtime libraries.

Unpack the package. Keep the program beside its `engines` folder. Run `./librarian`, or `.\librarian.exe` on Windows. No Python or Node installation is required.

#### Install, upgrade and recover

* On a Mac, keep the production `Librarian.app` and install a candidate under its distinct name in Applications. A development build can be used from its local output directory. The Swift window and Rust engine require macOS 13 or later. See section 12.1.
* The earlier Python program uses `librarian.sqlite`. Its Mac application normally uses `~/Library/Application Support/Librarian/`. The Rust program uses `library.sqlite3`, separate settings and separate credential references. The default Mac data directory is `~/Library/Application Support/ai.nampara.librarian-terminal/`. The CLI and a development build of the Mac app share the Rust profile. The active Rust profile can point elsewhere.

A candidate has a private default on the Mac at `~/Library/Application Support/IDENTIFIER.preview/Library/`, where IDENTIFIER is the bundle identifier. Its remembered list is in the adjacent `ai.nampara.librarian-desk/profiles.json`. Builds with the same identifier use the same defaults. Use a new identifier to isolate a second trial. Each entered key has a new account in the Rust credential service. An explicitly shared trusted profile can use the same saved credential. Selecting the same library for two builds exposes the same files to both. Close the first build and work on a copy for an upgrade trial.

A candidate uses its bundled PDFium, OCR runtime and models, including when the library contains older engines. Setup can verify those files. Reinstall the complete candidate to repair them. An explicit trusted Office renderer setting takes precedence. Without one the candidate uses its bundled LibreOffice. Ordinary CLI and development installations still support installing workspace engines.
* Keep a legacy library with its corresponding app. Open a separate empty folder for the Rust program. It refuses a folder containing `librarian.sqlite`, an unrecognized populated database and unsupported or ambiguous schema versions. It does not import the old queue, keys, annotations or history. Importing original documents again creates new jobs and editions.
* Before opening a valued Rust workspace in a new build, finish or pause the workers and close other clients. Preserve the previous application, the complete library, its configuration, the profile records and any external outputs. Copy while the database is closed, keeping any SQLite companion files. Use a disposable library for first launch. Check search, a known source, OCR and Office before selecting the new build for ordinary work.
* If the new build fails, quit it and any workers before returning to the earlier application and its matching library backup. Recover to a separate folder so the failed state remains available for diagnosis. Open it as a folder for local inspection. A restored or moved library can require fresh profile selection, credential entry and verification. An older executable may be unable to interpret a newer library. There is no automatic backup, downgrade or in-place conversion between the two generations.

### 2.2 Building from source

The Rust toolchain is pinned to 1.96.0 in `rust-toolchain.toml`.

```sh
cargo build --release --locked -p librarian-cli
./target/release/librarian
```

A source build carries no engines. The terminal checks local engines and asks before downloading missing files. The default keeps the installer offline. For command-line or graphical use, `librarian --library FOLDER engines install` installs PDFium, ONNX Runtime and the OCR models in that workspace. This requires a download. Use the same trusted folder at launch. To render Office pages, install LibreOffice or set `processing.office_renderer` to its `soffice` executable in the trusted profile.

### 2.3 Graphical interface

#### Open a window

| Entry point | How to start |
| --- | --- |
| Mac app | Open `Librarian.app` on macOS 13 or later. The app contains a Rust executable, the interface files and a Swift window using AppKit and WebKit. It uses private pipes and opens no browser listener. See section 12.1 for the local build |
| Local browser | In an interactive terminal run `librarian gui`. Open the exact address printed in the terminal in a browser on the same computer. Keep the terminal open |
| Private Cursive Portal | Start `librarian gui` on the computer running the Portal's browser. Open the printed address as a top-level page in that Portal. The address must reach the same computer's loopback interface. Embedded frames are refused |

Cursive on macOS uses Esc to return focus from a web Portal to the note. Choose **Enter page** to return to the reader. Use the page's **Close source** button to stay in the table. Other host shortcuts can also take precedence.

If a launch library opens directly, start in **Library**. Otherwise choose **Choose a library**. See the profile options below. For an existing library, opening can prepare missing tables and managed directories. Select the library name in the toolbar or **Library settings** → **Open another** to switch. Switching clears the current selection and uncommitted review. Resolve any unsaved settings and wait for a PDF parse to finish first.

Type an absolute path on the host computer or a path starting with `~/`. Keep the spaces in the path. File URLs and shell quoting are unnecessary. The Mac app has file and folder panels, accepts a single dropped file or folder for import and offers **Show in Finder** for available files. In a browser or Portal, enter host paths directly. Documents stay on the host during local processing. A paired page receives the settings, paths, text and image previews you request.

#### Pair a browser or Portal

1. Use a private terminal with interactive input and error output. The command listens on `127.0.0.1` at a port chosen for that run. Open the exact printed `http://127.0.0.1:PORT/` address, preserving the host and port. Keep the terminal and its contents private.
2. Type the eight digits into **Connect to Librarian** and select **Connect**. Each code is good for one pairing, for five minutes and up to five attempts. The page keeps its session key in memory. Refreshing or leaving the page loses it.
3. Press Return in the terminal to revoke the last page and generate another code. A session expires after 30 minutes without a library request or eight hours after code issuance. Live job and parse refreshes count. Checking whether a connection is still valid does not extend it. When a code is replaced, disconnected or expired, the next page starts with fresh file approvals. A visible page checks the connection every ten seconds and when you return to its tab. Already downloaded material may remain visible until the browser checks again. Use **Disconnect** on the welcome screen or in **Library settings** to revoke the session. Press Ctrl+C in the terminal to end the host.

Treat a paired page like access to your library and files. It can choose host paths, read documents, write outputs, change jobs and authorize provider calls. Use a private browser or Portal you trust. Keep the loopback address local. The host accepts the exact local host and origin. It provides no public URL, TLS endpoint, shared account or remote file upload. Closing a tab alone leaves the host running. Revocation stops further requests. It cannot recall content already displayed or work already submitted.

#### Libraries and profiles on the Mac

Choose **New library…**, select an empty or new folder and choose **Create library**. The app creates a profile and remembers it on this Mac. In an existing installation you can open the default, an explicitly launched profile or a shortcut under **Profiles on this Mac**. Use these privileges only with folders and settings you trust.

| How you opened the library | What the host can use |
| --- | --- |
| Trusted launch | `librarian --library FOLDER gui` selects that library for this invocation. The Mac app also accepts absolute `--library` and `--config` paths when launched directly. A custom configuration applies to the launch profile. A trusted profile can use its configured engines and, with verification and authorization, its provider |
| New profile or remembered shortcut selected in the Mac app | The host can use that profile and change its settings. A shortcut checks the library identity and configuration digest. A moved, replaced or externally reconfigured library can fail this check |
| Another folder entered in the chooser | Local extraction, PDF layout, reading, search, job inspection and export. No provider authorization, stored credential lookup, workspace engine execution, custom Office renderer or linked HTML images. The program can use the PDFium and Paddle engines beside the executable and Tesseract on the host search path |

Entering the path of an arbitrary existing folder does not enroll it. Open an existing trusted profile under **Profiles on this Mac**, or launch it explicitly after checking the folder and its configuration. Use **Remember profile** in **Library settings** to save a trusted profile for later. **Make default…** asks for confirmation before changing the default for both the Mac app and terminal. Saving a configuration alone leaves that choice in place. **Forget** removes a nondefault shortcut. It leaves the files, keys and jobs in place. If the profile is open, switch libraries to end that session. The app stores up to 64 entries in `profiles.json` next to `profiles.lock` in the `ai.nampara.librarian-desk` folder beside the default library directory.

In a browser or Portal, **Choose a library** accepts a host path. Check **Create a new library here if needed** for a fresh local folder. The host may run jobs with its already configured, trusted launch profile after your authorization. A paired page cannot manage profiles, enter keys, discover models, test the connection or install engines. A session key in a different terminal process stays in that process.

#### Change settings on the Mac

Open **Library settings** → **Change settings** in a trusted profile. Up and Down move between rows. Esc goes back. **Close** keeps a draft in the running host. **Discard…** asks before dropping your changes. Check for pending settings when you change libraries, reload or close the window. An active setup task blocks switching libraries. When it finishes, you can continue the switch you confirmed unless someone edited the draft again. On a normal quit the host stops the connection check, waits for its worker to exit and removes the check’s temporary database. Unsaved changes end with the draft. A request already sent may still be billed. A failed check of the saved connection can withdraw its verification. Discarding settings does not undo that finding.

| Row | Use |
| --- | --- |
| Provider | Choose a preset or set a custom server address and protocol. Check the destination before supplying a key or requesting a model list |
| API key | **Enter key…** and **Enter another key…** open the secure macOS sheet. A new key stays in memory until you save. Depending on the profile, you can return to a saved key, import the named environment variable or reconnect jobs that used a session key. **Remove the key from this setup** clears the draft reference and leaves existing system entries alone |
| Models | **List models** or **List again** contacts the selected server with the applicable credential. It sends no document. Select the text model and, if needed, a separate vision model. Check the reported capabilities. A change of server or key can make the list stale |
| Image reading | Choose whether new model jobs may send images. Check this separately from the model selection |
| Processing | Choose the cleaning pipeline and available editing and OCR options. The app shows the inputs for the selected pipeline. Use a detected language for Tesseract |
| Limits | Set requests and generated tokens per job, an optional dollar ceiling where prices are known, requests and tokens per minute, concurrency and timeout. Existing jobs keep their own limits |
| Connection check | Review the server, model choices and billing notice. Accept the stated request count and choose **Send billed check** or **Check again**. A separate vision check can make this two requests. A change of provider, server, protocol, credential or model requires another check. Enabling image reading also requires one if the earlier check sent no image |
| Local engines | Check **Needed** and **Missing**. In a development build, **Install engines** downloads missing pinned files and checks their digests. Candidates can verify their own engines. Installed files survive discarding the draft. With manifests present, **Verify engines** checks and tries to load local files without downloading |
| Diagnosis | Inspect the saved profile, effective access, engines and verification. After an error, check the selected server, model, key availability and recorded coverage before sending another request |

Choose **Review and save…**. Check the settings, verification and storage choice. Store a new key in the system credential store or choose **Use for this session only**. With no store, only session use is available. Reconnecting queued jobs keeps the replacement in memory. A session-only key has to be entered again after restart. **Save settings** uses the shared setup transaction. A stopped or failed check is not a successful verification. Keep the earlier configuration if the host reports an interrupted save. Reopen the same trusted profile to run recovery. See section 4 for the terminal procedure and credential rules.

#### Import and run

1. Choose **Import**. Select a file or folder and an output folder. The suggested folder is `Editions` inside the library. **Create the output folder if needed** is on by default. Under **Options**, **Include subfolders** recurses and **Body only** suppresses the title, front matter, summary, page markers and review notes.
2. Leave **Extract locally** selected to publish and index without provider calls. **Clean with AI** uses the saved model settings. **Do not send page images** turns off vision. **Transcript editing** requires the fast pipeline with editing enabled.
3. Select **Review files**. Check every filename, warning and destination. Folder scans skip symbolic links, managed storage and the chosen output subtree. Resolve any blocking message and review again. A change to the manifest, file metadata, effective configuration or destination can invalidate the review.
4. For AI work, check the provider, server address, models, material that may be sent and ceilings **per job**. The provider and credential identity in the job must match the verified trusted profile. Check the authorization box even for **Queue only**. An unpriced profile cannot estimate a total charge. A missing dollar ceiling leaves requests and generated tokens subject to their own limits.
5. **Queue only** saves the reviewed jobs. **Extract locally** or **Queue and run with AI** also starts the selected batch. The worker processes those job numbers in order, leaving other queued and interrupted jobs alone. A job normally snapshots its source on the first run. Leave the file in place until then.

Only one worker can process a workspace's queue. If a worker is busy, wait for it to finish before submitting a new batch. If a start fails after queueing, check **Queue** before importing again. **Closing a window or disconnecting leaves started batches running.** Switching libraries or stopping the browser host sends no cancellation request to a selected batch. The worker starts in a separate process group on Unix. A system shutdown or terminal signal can still interrupt a worker. Check the queue after an interruption.

A general worker started with the terminal's **q**, `run`, `clean` or a command with `--start` can process the entire queue, including earlier AI jobs. In particular, `clean --extract-only` sets the mode of the new jobs only.

#### Queue and review

| Control in Queue | Effect |
| --- | --- |
| Select a job | Show status, stage, progress, source, destination, latest events, requests, token counts, cache hits and recorded cost. **Refresh job** reads the current record |
| Start this job or Resume | Review the exact saved source and destination, including for retained documents. Confirm the job and authorize AI again if required. Paused, failed and eligible limit-stopped jobs continue from saved work |
| Pause or Cancel job | Apply to the selected document. A worker checks for the change at checkpoints. In-flight provider requests can still be billed. Originals and committed work remain. Cancel other jobs individually if needed |
| Usage and limits | Inspect consumption, held amounts, current limits and amendments. For an eligible stopped job, expand **Raise limits**, enter higher values, select **Review higher limits** and confirm. This records the change without starting work or resetting consumption. A dollar ceiling can only be raised if one already exists |
| New edition | Create a job with the retained original, earlier destination and current settings. Choose the method and review again. The previous edition remains available |
| Edits | Inspect the saved fast editing rounds and confirmation status when present |
| Read edition or Export | Open or export a published document. **Check edition** means the job published with findings |

**Interrupted** means a job was recorded as running when the app found no active worker in this library. Select **Refresh job** to check its state. If it still shows **Interrupted**, select **Pause**, then **Resume** and review the job before continuing. To return a cancelled job to the queue use `librarian resume ID` in that workspace. This command by itself starts no worker.

#### Read and export

**Library** shows published editions. **Search all editions** returns up to 100 matching passages. Enter opens the first hit and Down focuses the list once the current search returns. Use Up and Down between entries. On a narrow screen, select an entry to open it and use **Back to list** to return.

Click text, the margin or a table cell to open **Source**. Drag to select text. Tab to a margin button or into a table. Inside a table, move with the arrows, Home and End. Enter or Space inspects the focused entry. Choose **Close source** to return to the marked cell. Esc also works when the reader receives it and the library search field is inactive. The arrow keys work from there. Without a marked cell, keyboard dismissal returns focus to its opener when available. In a small embedded reader, opening a source may temporarily fill the window. Close it to return to the book.

| Source result | Interpretation |
| --- | --- |
| Original cell | The displayed slot leads to one recorded source position. Check the page or record and the original row and column. A spanned heading can cover a range. A blank can have a position and no image |
| Combined entry | More than one original supplied this position, for example the same column heading printed on several pages. Choose which one to inspect |
| Possible matches by text | Matching words or numbers can refer to different places. Choose one and compare the surrounding material |
| No cell could be verified | Consult the contributing passages or verify the original. An unavailable or changed asset can prevent a cell lookup |

Use **Find a word or cell** to search the sources for this passage. The pane distinguishes literal matches, text separated by Markdown formatting and other contributors. **Previous** and **Next** move through groups of up to 60 matching cells.

**See original** opens the recorded evidence. **See cell** opens the cell image and marks its verified position in the edition. For example, a price can appear twice in one row. Choose the original column you want. The reader follows its position even when both prices are identical. A cell already in view stays in place. The reader scrolls a clipped cell into view if it fits.

- A long table loads up to 250 body rows at a time. A wide table loads fewer rows, based on 1,500 cells divided by the width of the first row, with a minimum of one row.
- A distant choice adds the group containing the cell. The header and previously displayed rows stay in the table. **Show rows** fills a gap from either end. Its range counts from the start of the edition table, including the header. Source coordinates still refer to the original page or record. **Show more rows** adds the next group at the end.
- In a Markdown table, **Up** and **Down** reach the adjacent row even across a gap. Closing **Source** from the keyboard returns focus to the chosen cell when available.
- If a position cannot be verified or displayed, the pane says so and clears the previous mark. This can happen with edited or repeated cells, tables shown as plain text or unnumbered nested tables. An HTML table with row spans loads in order. Use **Show more rows** to continue reading it.

Select the image to switch between **Actual size** and **Fit width**. A single verified selection can open its crop automatically. A new source choice supersedes an earlier preview request. A flagged passage has a review button with its number of findings.

Follow a recognized internal reference or footnote to its destination. Use **Back to text** to return to the referring passage. Missing or conflicting destinations leave the current passage in place. The DOCX reader keeps ordinary footnotes and endnotes, including number zero. It skips separator records. Missing or repeated definitions produce a review finding at the reference. A reference without a valid number is marked unresolved. In a table the cell carries the note label as plain text. A vertical merge continues through empty cells. If its continuation contains text, Librarian preserves that cell at its own row and column and flags the merge for review. The cell limit applies to spans recorded directly on a cell and to spans in its properties. A nested table does not set the span of its enclosing cell. An unreadable XML part stops extraction. A fresh DOCX import uses a new extraction key. Existing editions retain their earlier readings. Text and source images never run code from the document.

**Edition details** includes **Verify original**, **Published Markdown**, **Activity and costs** and **New edition**. **Corrections** on editorial editions saves a replacement and a reason privately for a recorded review unit. The original, accepted body, search index and publication remain unchanged. **Export** writes a separate Markdown, plain text or Open Knowledge Format copy using the current presentation settings. No model runs.

The reader displays accepted blocks from the database. Its formatted view supports common Markdown elements and can fall back to plain source for large or complex passages. It renders supported table markup and resolves internal references within the accepted edition. External links and other raw HTML stay inert. **Published Markdown** reads a regular file at the recorded destination and checks its BLAKE3 digest. If it has moved or changed, open the file separately or export the accepted edition. In a folder opened without profile privileges, the host limits external publication reads to the destination approved for that job in this session. Accepted text under **Library** remains available.

#### PDF layout

Choose **PDF layout** → **Parse a PDF**. Supply a PDF or folder and the results folder, initially `Layout` inside the library. Options cover subfolders, local OCR, positioned words, page boundaries, running headers and footers, and plain Markdown. Review the files and select **Parse PDF**. This process runs one batch at a time in the host. **Stop after this PDF** or closing the host requests a stop after the current file. Disconnecting a page leaves the host and parse running.

Select a run in **Layout history** to see counts, failures and skipped files. Choose a file, use the page number or arrows to inspect reading order and coordinates, or open **Markdown**. The Mac app can reveal either output in Finder. History stores up to 20 results. The inspector verifies both outputs on first use and prepares one page index. It reuses the index while the files agree with that reading. For earlier records without a layout digest, the first successful reading in this open library supplies the comparison. Open a fresh parse if the inspector detects a change. For another folder selected in the window, earlier external outputs require a trusted profile. The host can still inspect outputs under that library and results it parsed this session.

#### Keys and limits

Use Command on the Mac and Ctrl in a browser where the browser passes the shortcut through. Browser and Portal shortcuts may take precedence.

| Key | Action |
| --- | --- |
| Command or Ctrl with O, Shift+O or F | Import, open a library or search |
| Command or Ctrl with 1, 2 or 3 | Library, Queue or PDF layout |
| Esc | Back in setup, close a dialog, clear a search, close the source or return from the reading pane. In a macOS Cursive web Portal, return focus to the note |
| Enter or Down in Search | Open the first result or move to the list |
| Up or Down in a list or the setup overview | Move between entries |
| Arrows, Home or End in a table | Move between rendered entries, or to the first or last entry of the row |
| Enter or Space on a cell or margin button | Inspect the source |
| Mac app Command with =, - or 0 | Zoom in, zoom out or restore actual size. The range is 75% to 160% |
| Mac app Command with Shift+/, M, H, W or Q | Help, minimize, hide, close the window or quit. Closing the last window quits the app |
| Mac app Command with Z, Shift+Z, X, C, V or A | Undo, redo, cut, copy, paste or select all |

The window accepts one file or folder per import. A preview holds up to 1,000 files and 2 MiB of expanded path text. Each typed path is limited to 4,096 UTF-8 bytes. Search and source queries allow 1,024 bytes. The library and queue show up to 50 items at a time and the reader requests 40 blocks per page. Markdown is read in chunks of up to 256 KiB. Previews are limited to 2,048 pixels on the longest side and 4 MiB of PNG data. The decoder accepts up to 128 MiB and 64 million pixels. Parse history reads allow 128 MiB and layout reads 512 MiB. A private correction allows 128 KiB for its replacement and 4 KiB for its reason. Requests allow 256 KiB and replies 8 MiB including their JSON. For a large result, open the file directly or choose a smaller batch.

## 3. Workspace and files

### 3.1 Location

The workspace is the folder in which the program keeps its configuration, originals, queue and search index. Choose it in Setup or open one for the current graphical session.

The default workspace is the per-user local application data folder for `librarian-terminal`. On Linux this is `~/.local/share/librarian-terminal`. The command `librarian config path` prints the configuration file in use.

The file `active-profile.json` in the default workspace folder records the workspace and configuration file chosen in Setup. Later launches use this profile unless `--library FOLDER` selects another workspace and its `FOLDER/config.toml` for that invocation. If the workspace part, provider part or full sequence of Setup is saved in that invocation, the folder becomes the active workspace. The option `--config` selects a configuration file for one invocation. No Librarian environment variable selects the workspace. On Linux the default location follows `XDG_DATA_HOME`.

Most commands create the workspace folder, its `originals`, `assets` and `engines` folders and its database if absent. `parse`, `convert`, `inspect`, `prompts` and `config` do not initialize a library. `setup` and `tui` prepare it after selection. `gui` opens an established explicit workspace or asks for a choice. Use **New library…** in the Mac app or the creation checkbox in a paired browser.

### 3.2 Contents

| Path in the workspace | Purpose |
| --- | --- |
| `config.toml` | Configuration |
| `verification.json` | The last successful connection check for this workspace: the fingerprint of what it covered, the date, the model, the token counts, the estimated cost where prices are known, whether the check sent an image and whether a text model was checked separately |
| `setup-complete.json` | Written by earlier releases. Read while the workspace has no `verification.json`, which the terminal interface and Setup write from it at their next start. No longer written |
| `pending-credential.json` | Present while a key is being stored, and afterwards only if that was interrupted. Names the key's account and endpoint, never the key. See section 4.4 |
| `library.sqlite3` | Queue, checkpoints, caches, catalog and search index. For the fast pipeline also the pad and its sections (`editor_documents`), the brief (`editor_briefs`), the rounds of every section (`editor_sections`) and the record of every finished section (`clean_ledger`). The files `library.sqlite3-wal` and `library.sqlite3-shm` beside it belong to the database |
| `worker.lock` | Held by the one worker that may process the queue |
| `edition-export.lock` | Serializes selection and publication of re-exported edition filenames |
| `worker.log` | Error output of a worker started from the terminal interface |
| `originals/` | One unmodified copy of every imported source, named by content hash |
| `assets/` | Extracted and rendered images, named by content hash |
| `engines/` | Installed PDF and OCR engines, each with `manifest.json` |
| `.librarian-work/job-N/pages/` | Editorial pipeline. For each page of job N, numbered with six digits: the image (`.png`), a reduced copy for the model (`.model-WIDTH.png`), and `.ocr.json`, `.visual.md`, `.copyedited.md`, `.typeset.md` |
| `.librarian-work/job-N/office/` | The PDF made from an office document, and `conversion.log` |
| `.librarian-work/job-N/editorial-report.json` | Diagnostics of the editorial run |
| `prepared/` | Destination used by the `prepare` command |
| `setup-draft.json` | Answers of an unfinished run of the provider part or of the full sequence: the workspace chosen, the configuration and the step. Kept in the workspace that was active when Setup began. Holds the account name of a key, never the key. See section 4.3 |
| `setup-profile-*.toml` and two unnamed temporary items | Present only while a connection check runs |
| `import-draft.json` | Unsubmitted "Clean documents with AI" form |
| `parse-draft.json` | Last state of the "Parse PDFs" form |
| `parse-history.json` | The 20 most recent parse results shared by the terminal and graphical interfaces. Includes host paths, file statistics and failures |
| `Editions/` and `Layout/` | Suggested graphical output folders. Users may select other destinations |

A source file is never modified. A published file is never replaced. Protect the workspace and output folders as copies of the source material. The database can contain document text, model inputs and replies, corrections and usage records. History and job records contain host paths. The graphical host checks the selected folder, database and managed directories again during use. Linked or replaced files can prevent opening the workspace or reading evidence. Reopen the library if its location changes.

### 3.3 Environment variables

| Variable | Use |
| --- | --- |
| The name held in `provider.key_env` | The API key, when the configuration holds no credential reference |
| `LIBRARIAN_SESSION_<ACCOUNT>` | A session key, set by the terminal interface for the worker it starts |
| `VISUAL`, `EDITOR` | The editor started by `config edit` |
| `HOME`, `USERPROFILE` | The home folder that `~` stands for in a typed path |
| `NO_COLOR` | Set to a value that is not empty, the terminal interface uses no color (section 5.11) |
| `ProgramFiles`, `ProgramFiles(x86)`, `PATH` | Searched for LibreOffice |

LibreOffice is started with `SAL_USE_VCLPLUGIN=svp` and, on Linux, with `LD_LIBRARY_PATH` set to its own libraries.

## 4. Setup

Setup is in parts. Each part is asked for when it is needed, and each can be opened on its own.

| Part | Asked for | Steps |
| --- | --- | --- |
| Workspace | At the first start, after the welcome screen, before Home | Choose the folder; prepare it |
| AI provider | When work that calls a model is first queued or started, and in the guided tour, on the quick path (section 4.1). From the Setup menu, with every question | Provider; key; whether to remember the key; model list; model; per-document limit; connection check; save. The quick path leaves out the questions on remembering the key, the model and the limit |
| Processing defaults | From the Setup menu | One screen |
| Markdown output defaults | From the Setup menu | One screen |
| Local engines | When an engine is first needed, or from the Setup menu | One automatic step |
| Every step in order | From the Setup menu, or `librarian setup` | All of the above |

The terminal interface asks for the workspace whenever the configuration file it is to use does not exist: at the first start, and when `--library` names a new folder. It first shows the welcome screen, which offers "Guided start (recommended)" and "Skip — go to Home". Both continue with the workspace part. The guided start then continues with the guided tour (section 5.8); the other choice shows Home. Esc in the workspace part returns to the welcome screen, and Esc on the welcome screen closes the program. Nothing else is asked. PDFs can be parsed at once. No provider, key or payment is involved until work that calls a model is chosen.

### 4.1 The quick path

The provider part runs on the quick path when work that calls a model finds the provider not ready (sections 5.1 and 5.5), and in the guided tour. Its first screen proposes the recommended provider, Cerebras, and offers:

| Entry | Effect |
| --- | --- |
| Keep PROVIDER · MODEL | Shown when another provider with a model is configured. The provider in force is kept |
| Use Cerebras (recommended) · fast; model qwen-3.8-27b | The Cerebras preset is applied (section 4.6), and the model is chosen as stated below |
| Choose another provider… | The full list of providers. The rest of the part then asks every question, as from the Setup menu |

The key step follows as described in section 4.4. The other questions are not asked.

| Question | On the quick path |
| --- | --- |
| Whether to remember the key | The key is remembered. The Save screen offers "Save, but keep the key for this session only" in addition to "Save" |
| Model | The model in force is kept when the provider lists it. Otherwise the recommended model of the provider is taken when the provider lists it: `qwen-3.8-27b` for Cerebras. Otherwise the list of models is shown |
| Per-document limit | The limits in force are kept |

The model list, the connection check and Save are as on the full path. Going back from the connection check returns to the key step. The configuration, the key and the verification record are not changed until Save, as on the full path.

### 4.2 The Setup menu

Press **f** on Home. The menu shows three lines of state and the parts.

| Line | Possible states |
| --- | --- |
| Workspace | The folder |
| AI provider | "not connected"; the provider and model followed by "connection verified DATE", "not verified", or "the session key has not been entered in this session"; or a note that it is not used because editing, classification and visual reading are off |
| Local engines | "PDF and OCR engines installed"; "PDF engine installed; OCR engine not installed"; "not installed; installed when first needed" |

| Entry | Action |
| --- | --- |
| Connect an AI provider, or Change the AI provider, key or model | The provider part |
| Test the connection again (billed) | Shown when a provider is connected. See section 4.5 |
| Processing defaults | Copyediting, classification, image reading, OCR engine, Tesseract language, house style, pipeline, reasoning effort, pages read at once, class override, office renderer. See section 4.7 |
| Markdown output defaults | Front matter, title, synopsis, page markers, review notes, file name pattern |
| Install or check the local engines | Loads the engines the configuration uses and installs those that are missing |
| Change the workspace | The workspace part |
| Go through every step in order | The full sequence. It begins with a welcome screen when no workspace exists |
| Take the guided tour | Returns to Home and starts the guided tour (section 5.8) |
| Back to Home | Leaves the menu |

### 4.3 Navigation and saving

Esc means Back on every screen of Setup. It returns to the previous question. Esc at the first screen of a part leaves the part.

An automatic step shows its progress. After it completes, **x**, Enter or Space continues, and Esc goes back and keeps the result. Going back never lands on an automatic step: a step whose result still holds is passed over in both directions, and one whose result no longer holds runs again on the way forward.

Esc while an automatic step runs stops waiting for it and goes back.

| Step | Esc while it runs |
| --- | --- |
| Workspace preparation | The folder and database are still created. Their result is not used |
| Model list | The request is not interrupted. Its result is not used |
| Engines | The download is abandoned. An engine already installed stays |
| Connection check | The worker process is stopped. Nothing is recorded. The request may already have been sent and billed. The check question is shown again |
| Reading a saved key | Returns to the key step |

A result holds for as long as what it depends on is unchanged.

| Result | Depends on |
| --- | --- |
| Workspace prepared | The workspace folder |
| Model list | The preset, the protocol, the endpoint and the key's account (or the name of the environment variable) |
| Engines loaded | The workspace folder and the OCR engine setting |
| Connection check passed in this run | The fingerprint of section 4.5, and no key having been entered or reconnected since |
| Connection check on record | The fingerprint, no key having been entered in this run, and the record belonging to the workspace now chosen. A record of a check that sent no image holds only while the pipeline is `fast` and image reading is off |

A step that fails shows the reason and offers "Try this step again" and "Back". A failed step cannot be passed.

Until a part is saved, the configuration file, the credential store, the verification record and the active workspace are unchanged. Three things are written earlier: the answers, in `setup-draft.json`; the workspace folder and its database, by the preparation step; and engines, by the engines step. The connection check writes temporary files in the workspace and removes them. Choosing "Reconnect the previous session key" replaces, in memory, the key held under the earlier reference.

The provider part and the full sequence end with a summary and one entry, "Save". The single-screen parts end with "Save and return". The workspace part is saved when its preparation step is continued. The engines part has nothing to save; its effect is the installed engines. Leaving a part before it is saved leaves the configuration in force, its stored key and the queued jobs as they were. Each job keeps the configuration it was queued with; Setup never alters a queued job.

The answers of the provider part and of the full sequence are written to `setup-draft.json` before each step. The file is removed when the part is saved, or when the part is left at its first step with nothing changed. Otherwise it remains, also after Ctrl+S, and the next run of that part asks "Resume the saved setup" or "Start from the current configuration". A key is never kept in the draft; a key entered before the interruption must be entered again.

The workspace step offers "Use this workspace", "Browse for a workspace" and "Type a workspace path". A folder that already holds a configuration is offered as "Open this workspace with its settings" or "Choose another folder".

The limit step offers $0.25, $1.00 or $5.00 per document, the current limit, or no dollar limit. Where the model has no prices it offers 100,000 or 1,000,000 output tokens per document, or the current limits.

During the guided tour each step of Setup shows a caption that says what the step is for and which key continues.

### 4.4 Keys

The key step offers the entries that apply.

| Entry | Shown when |
| --- | --- |
| Use the key entered a moment ago | The configuration still refers to a key entered in this run. Choosing another provider or endpoint discards that key |
| Use the saved key | The configuration refers to a stored key, or to a session key present in this process, and no key entered in this run is in use. Choosing it reads the key in an automatic step; the system may ask to unlock its store |
| Paste a new API key | Always |
| Import the key from VARIABLE | The variable named by `provider.key_env` is set. Setup names one only for OpenAI (`OPENAI_API_KEY`) and Anthropic (`ANTHROPIC_API_KEY`). The value is copied and treated as a newly entered key |
| This local server needs no key | The endpoint is on the local host. Choosing it clears `credential` and `key_env` |
| Open the provider's API-key page | The preset has one. It is opened with the system's `open`, `xdg-open` or `rundll32` command |

A pasted key is shown as dots. White space before and after it is removed; white space inside it is refused. It is held in the memory of the program under a new reference. The next step asks whether to remember it; on the quick path it is remembered unless the Save screen's session-only entry is chosen.

| Choice | Effect |
| --- | --- |
| Remember it in the system credential store | When the part is saved, the key is written to the store under the service name `ai.nampara.librarian.terminal` and a new account name, and read back to confirm it. The stores are Keychain on macOS, Credential Manager on Windows and Secret Service on Linux |
| Keep it for this session only | Nothing is stored. The key stays in memory, and a worker started from the terminal interface receives it through an environment variable of the worker process. It is not available after the program exits. When work that calls a model then finds it missing, the screen "The API key is needed again" asks for it (section 5.1); entering it there sends no request. It can also be entered again in the provider part, which requires a new connection check |
| Reconnect the previous session key, including its queued jobs | Shown when the configuration in force uses a session key for the same endpoint; the selection then starts on it. The entered key is placed under that earlier reference at once, in memory, so that jobs queued under it can run. `namespace` is set to the earlier account |

Saving proceeds in this order.

1. An earlier interruption is settled, if there is one and the store can be reached.
2. The configuration is validated and the workspace folder is created.
3. If the key is to be remembered: the store is asked whether it is available; `pending-credential.json` is written; the key is written to the store and read back.
4. The configuration is written.
5. `pending-credential.json` is removed.
6. `verification.json` is written.
7. `active-profile.json` is written.

The key and the configuration take effect together at step 4.

| Failure | Outcome |
| --- | --- |
| The store is not available | Nothing is written. The earlier configuration and key stay in force |
| The key cannot be written, or is not read back as written | The program attempts to remove the entry. The configuration is not written. The earlier configuration and key stay in force |
| The configuration cannot be written | The key written a moment before is removed again. The earlier configuration and key stay in force |
| The verification record or the active workspace cannot be written | The configuration and key are already in force. The screen says so and names the record that is missing. "Try again" writes it |
| The program stops between step 3 and step 4 | `pending-credential.json` remains. See below |

For the first three failures the screen is headed "The setup was not saved". It states the failure; where the system gave a cause in other words, it adds "The system reported:" and that cause. It offers "Try again" and "Back"; when a new key was to be stored it also offers "Keep the key for this session only, and save", and when the store is not available the selection starts on that entry.

When a new key is to be remembered and the computer has no system credential store that the program can use, the Save screen says so before anything is saved: "This computer has no system credential store that Librarian can use, so the key can be kept for this session only. It is asked for again after a restart." Its selection then starts on the session-only entry.

An interruption is settled when the terminal interface next opens Home in that workspace, when a part of Setup is next opened there, or at the next save, provided the store can be reached. If no configuration refers to the account named in `pending-credential.json` as a stored key, that key is removed from the store. The file is then removed. If the removal fails, or the store cannot be reached, the file stays and the attempt is repeated later. The commands `run`, `clean` and the others do not settle it.

A key that existed before is never changed or removed. Every key entered, other than one reconnected to a session reference, has a new account name, so an earlier key stays available to jobs queued with it.

The configuration file holds a reference to the key: the account name, the endpoint and whether it is a session key. The key itself is not written to the configuration file, job records, logs, drafts or command-line arguments. A saved key is bound to its endpoint and is refused for any other. For scripted use without Setup, the key may be supplied in the environment variable named by `provider.key_env`.

### 4.5 The connection check

A separate worker checks the provider. Treat the requests as billable. With separate text and vision models, an image check also checks the text model. The screen gives the maximum request count before you proceed.

| Form | Sent when | Request | Confirms |
| --- | --- | --- | --- |
| Text check | `processing.pipeline` is `fast` and `processing.vision` is off | One built-in damaged sentence and at most 1,024 generated tokens. No image is sent | The key, the model and a structured reply. The reply must hold the repaired sentence |
| Image check | In every other case | One small built-in image and at most 1,024 generated tokens | The key, image input and a structured reply |

Neither form sends a document. Neither measures the quality of document processing. The screen states the billing, and what is sent, before the request is sent. The worker time limit is the configured timeout multiplied by the request count, plus 30 seconds. A request that has already left the host may still be billed when you stop waiting.

A successful check is recorded in `verification.json` with a fingerprint and the field `image`, which is `true` for an image check and `false` for a text check. In the provider part and the full sequence it is recorded when the part is saved; the test in the Setup menu records it at once. The fingerprint covers the protocol (`kind`), the endpoint, the account name of the key (or the name of the environment variable when no key is stored), `model`, `vision_model` and `structured_output`. It does not cover `reasoning_effort`.

A text check covers the fast pipeline with image reading off. An image check also covers text-only work with the same fingerprint. For two distinct models an image record must include a successful text check (`text_model_checked`). Older records without `image` count as image checks. Older records without `text_model_checked` carry no evidence of the separate request.

| Change | New check required |
| --- | --- |
| Output defaults, processing defaults, house style, OCR settings, reasoning effort | No. Two exceptions. After a text check, turning image reading on or choosing the editorial or archival pipeline requires a new check. In a workspace set up by an earlier release, before the terminal interface or Setup has been started once with this release, a change of the OCR engine or language through `config set` or `config edit` requires a new check |
| Request, token and cost limits; prices; concurrency; timeouts; rate limits | No |
| Storing a session key in the credential store under the same account | No |
| Provider, endpoint or protocol | Yes |
| A key entered again, replaced or reconnected | Yes, including when a check was passed earlier in the same run |
| Model, vision model, or structured-output mode | Yes |
| A workspace that has no record of its own | Yes. An existing workspace opened in Setup is judged by its own record |

The check step has two forms. When a check covers the configuration it shows the date and offers "Continue without a new request", "Test the connection again (billed)" and "Choose a different model". Otherwise it begins "Before this setup is saved, Librarian checks that the key and the model work." when the workspace has no check on record, and otherwise states that the provider, key or model is new or has changed, or that image reading was turned on after a check that sent no image. It offers "Run the connection check (billed)" and "Choose a different model", and, unless the pipeline is already `fast` with image reading off, "Use text only: the fast pipeline with image reading off". That entry is for a model that accepts no images. It sets `processing.pipeline` to `fast` and `processing.vision` to false in the answers and shows the check step again, which then sends the text check. The provider part, and the full sequence unless the provider is left for later, cannot be saved without a check that covers the configuration.

"Test the connection again" in the Setup menu sends the check for the configuration in force, in the form that configuration calls for. A pass is recorded. A failure withdraws the record, and work that calls a model then asks for a successful check first. A failure here includes a timeout, an invalid configuration and a session key that is not present. Esc while the request is in flight records nothing.

A test that fails inside the provider part means that no check covers that configuration in the part. If the configuration tested is the one in force, its record is withdrawn on disk as well.

Verified provider access, installed local engines, and the quality of a processed document are three separate things. The first is recorded in `verification.json`. The second is read from the engine files each time it is shown. Nothing records the third.

### 4.6 Other particulars

- **Provider list.** Ten presets carry a published vision score dated 2026-11-06 from `arena.ai/leaderboard/chat/vision` and are sorted by it. The other fourteen (gateways, hosting providers, local servers and the custom endpoint) follow, labelled "unranked / catalog-dependent". The score is a sorting aid and not a statement of quality. Cerebras is labelled "(recommended for speed)": it is the provider the quick path proposes, because it serves open models at high speed. In the full sequence the list ends with "Leave the AI provider for later (parsing needs none)".
- **Custom endpoint.** The entry asks for a URL and a protocol. Both open on the present values. Changing the URL clears the key and the model.
- **Returning to the provider in force.** Choosing another preset and then the original one restores the original settings, including its key reference and model.
- **Model list.** The list is requested from `{endpoint}/models` (xAI and Fireworks use their own list addresses), with a time limit of 45 seconds and at most 100 pages. Entries marked inactive, entries for embedding, image, audio, moderation or reranking models, and entries that produce no text are dropped. The list always comes from the provider. If the request fails, Setup reports the failure and does not substitute a stored list. Every remaining model is listed, with one of three labels: "image input reported", "text only" or "image support unverified". The recommended model of the provider, where it has one (`qwen-3.8-27b` for Cerebras), is labelled "(recommended)", and the selection starts on it when the model in force is not listed. A model labelled "image support unverified" is tested by the connection check when the check sends an image. Choosing a model labelled "text only" while image reading is on, or while the pipeline is not `fast`, sets `processing.pipeline` to `fast` and `processing.vision` to false and shows the notice "Image reading is now off". Both values take effect when the part is saved. A text-only model cannot read images. A model with a context below 16,384 tokens or an output limit below 1,024 tokens is refused. "Ask the provider for the list again" repeats the request.
- **Prices.** Prices are shown only where the provider's list supplies them (OpenRouter, xAI) and for one Anthropic model with a recorded rate. A missing price is not treated as zero. Without prices no dollar limit can be set, and a limit on generated tokens is offered instead.
- **Values set by the provider part.** Choosing a preset sets `catalog_id`, `base_url`, `kind`, `structured_output`, `key_env`, `prompt_cache`, `concurrency`, `requests_per_minute` and `tokens_per_minute`, and clears the prices, `max_cost` and `reasoning_effort`. It sets `temperature` to 0 for Cerebras and Groq and clears it for every other preset. A preset with a different endpoint also clears `credential`, `model` and `vision_model`. The Cerebras and Groq presets set `concurrency` to 16, `requests_per_minute` to 900 and `tokens_per_minute` to 450000. Every other preset sets them to the defaults 3, 60 and 120000. The custom protocol sets `prompt_cache` to `ephemeral` for Anthropic Messages and to `off` otherwise. Choosing a model sets `model` and `vision_model`, sets `reasoning_effort` to `low` for a model identifier containing `gpt-oss`, to `none` for one containing `qwen-3` or `qwen3`, and to empty otherwise, sets `context_tokens` to the reported context but at most 32,768, sets `max_output_tokens` to the reported limit within 256 to 8,192 and at most a quarter of the context, and copies any prices. Entering a key sets `credential` and sets `namespace` to the account name.
- **Changing the workspace.** A folder that already holds a configuration is opened with its own settings, its own key reference and its own verification record. A new folder starts from the settings in force; it has no verification record, so its first use of the provider asks for a connection check.
- **`librarian setup`.** The command runs the full sequence and exits when it is saved. It does not open Home.
- **Workspaces set up by earlier releases.** The saved fingerprint must match and the check must cover the models in use. An earlier image check without a separate text result cannot verify a two-model configuration. The terminal interface and Setup write `verification.json` from it when they are next started.

### 4.7 Processing defaults

The screen lists the rows below. Enter or Space switches a box or opens a value. The values apply to documents queued after the part is saved.

| Row | Configuration key | Notes |
| --- | --- | --- |
| Copyedit prose | `processing.edit` | A box |
| Classify and describe documents | `processing.classify` | A box |
| Read pictures and image files with the model | `processing.vision` | A box. This is the label while the pipeline is `fast`. Otherwise the label is "Visual reading of every page" |
| OCR | `processing.ocr` | The bundled engine, Tesseract, none (the model reads the page images), or off |
| Tesseract language | `processing.ocr_language` | Shown while the OCR engine is Tesseract. Chosen from the languages installed |
| House style… | `processing.house_style` | Text |
| Pipeline | `processing.pipeline` | Fast, Editorial or Archival |
| Reasoning effort | `provider.reasoning_effort` | One word of at most 16 letters, stored in lower case, or nothing. Shown as "not sent; the model's default applies" when empty. Any other entry is refused and the value is unchanged |
| Pages read at once | `processing.page_concurrency` | A whole number from 1 to 16. Not shown while the pipeline is `fast` |
| Class override | `processing.classification_override` | A class code, or nothing |
| Office renderer | `processing.office_renderer` | A path, or nothing |

The last row saves the part, or continues in the full sequence. No row calls for a new connection check, with the exceptions stated in section 4.5.

## 5. Terminal interface

Start the terminal interface with `librarian` or `librarian tui`. It requires an interactive terminal. At the first start it shows the welcome screen and asks for the workspace (section 4), and then shows Home or, after "Guided start", the guided tour (section 5.8).

Every screen has the same frame. The top line shows the name of the program and where you are, with parts separated by "›" and, in Setup, the step number at the right. The bottom lines list only the keys that apply on that screen, each with what it does. While the guided tour runs, its caption is shown above the keys. Colors are described in section 5.11. The smallest supported terminal is 80 columns by 24 lines.

### 5.1 Home

Home has a status line, two panes, a detail panel, a message line and the key hints. The status line shows the AI provider, marked "●" when it is ready and "○" when it is not, with the model and "ready", "not verified", "key needed this session" or "not connected · n connects it", and the counts of documents by state; a count of zero is left out. The left pane, "What do you want to do?", lists seven actions. The right pane, "Documents · newest first", lists the jobs of the workspace. The screen refreshes ten times a second. The 1,000 most recent jobs are listed and counted.

Each document takes two lines. The first shows a mark of its state, the job number and the file name. The second shows the status and, while it differs from the status, the stage (section 9.6); for a running document it shows the stage, a bar and the counts done and in all instead. The marks are:

| Mark | State |
| --- | --- |
| ✓ | complete |
| ! | needs review |
| ▶, or a turning spinner on Home | running |
| … | queued |
| ‖ | paused |
| $ | stopped at a limit |
| ✗ | failed |
| × | cancelled |

The detail panel of a document shows any error, the status, the source, the destination or the published file, and the requests, requests answered from the cache, tokens in and out, and the cost where prices are known. The detail panel of a document stopped at a limit begins "Stopped at a limit; r raises it and resumes." With no document selected, the detail panel shows the workspace folder, the state of the AI provider, the state of the local engines and the last parse. While the provider is not ready, the description of **n** reads "Asks for the API key when you queue." The descriptions of the actions are shown only when the terminal is tall enough. When the terminal interface opens, the message line shows the last parse.

| Key | Action |
| --- | --- |
| Up, Down | Move within the focused pane |
| Tab, Shift+Tab | Switch panes |
| Left | Focus the actions pane |
| Right | Focus the documents pane |
| Enter, Space | Run the focused action, or open the menu of the focused document |
| n | Clean documents with AI |
| e | Extract to the library. Open the same import form with local extraction selected. |
| a | Parse PDFs now |
| v | Open PDF Studio to import or edit a portable PDF project |
| q | Start the queue |
| s | Search the library |
| f | Setup |
| g | Guided tour (section 5.8) |
| h | Help. On the help page, **g** starts the guided tour |
| w | Watch a document live (section 5.9): the selected document when the documents pane has focus; otherwise the running document, or else the newest |
| p | Pause the selected document |
| r | Resume the selected document, or run it again |
| c | Cancel the selected document |
| Esc | Close the terminal interface. A running worker continues |
| Ctrl+S | Save drafts, pause all queued and running jobs in the workspace, and exit |

Letter keys are lower case. They act from either pane. The keys **p**, **r** and **c** act on the document highlighted in the right pane, whichever pane has focus. The pane cannot be switched while the document list is empty. Ctrl+C has no function in the terminal interface.

**q** starts one background worker for the workspace. If nothing is queued, no worker is started and the message line says so. If a worker is already running, none is started. Before the worker starts, the provider is checked. When a queued or running job calls a model, and the provider of the configuration in force is not ready, the screen "An AI provider is needed" is shown. It gives the reason (no provider connected, a session key not yet entered, or a provider not verified since it changed) and offers "Connect the AI provider now", which runs the provider part of Setup on the quick path (section 4.1), and "Back". If the provider is not ready afterwards, the worker is not started, the jobs stay queued, and the message line reads "The queue was not started: the AI provider is not connected." A job calls a model when copyediting, classification or image reading is on in the configuration it was queued with. The terminal checks which local engines the queued jobs require. If any are missing, the selected action returns to the queue. Only **Download engine files and continue** authorizes a download for this request. The PDF engine is needed by a PDF, and by every job of the editorial pipeline that renders pages. The OCR runtime and models are needed, when the job's `ocr` is `paddle`, by such an editorial job and by an image file when Tesseract lacks the selected language. A text file needs no engine. If a needed engine cannot be installed the worker is not started and the jobs stay queued. Fast and archival PDF jobs can run without OCR. If both the requested Paddle reader and a suitable Tesseract installation are missing, choose **Skip the download and start without OCR** to proceed. Any unread scanned pages appear in the result. A failed installation or Esc leaves the jobs queued. A failed download names the host that could not be reached. When the provider in force is not ready only because its session key has not been entered in this session, the screen "The API key is needed again" is shown instead of "An AI provider is needed". It offers "Enter the PROVIDER key for this session", "Connect a different provider or key…" and "Back". The first asks for the key, shown as dots, and places it under the reference that the configuration and the queued jobs already carry, in memory. No request is sent: the recorded connection check still covers that reference, and a wrong key shows at the first request. The second opens the provider part as above. If a queued job uses another session key that is not present, the worker is started and the message line gives the number of saved profiles that need a session key; those jobs fail with a credential error and the others proceed.

**r** acts on the selected document according to its status.

| Status | Action |
| --- | --- |
| Paused, cancelled | Returned to the queue; it continues from its last checkpoint |
| Stopped at a limit | If a ceiling still stops it, the limits screen of section 5.3 opens. If none does, it is returned to the queue |
| Complete, needs review, prepared, failed | A new job is queued from the retained original with the current configuration; the earlier result is kept. If that configuration calls a model and the provider is not ready, the provider is asked for first; if that is declined, nothing is queued |
| Queued, running | Unchanged |

The worker is then started as by **q**, with the same check of the provider, except when the limits screen is left without a raise or the provider question is declined.

### 5.2 Document menu

Enter or Space on a document opens its menu. The entries shown depend on the state of the job.

| Entry | Shown when the job is |
| --- | --- |
| Read the result | Published |
| Export this edition | Complete or needs review. Choose Clean Markdown, Listenable plain text or Open Knowledge Format bundle, then select or create the destination in the folder browser |
| Watch live progress | Queued or running. Opens the live view (section 5.9) |
| Review notes | Needs review. Shows specific findings and OCR coverage |
| Read what the cleaning changed | Any state, when an editing record is kept for the job. The fast pipeline keeps one |
| Open the result screen | Complete, needs review, prepared or failed (section 5.10) |
| Read diagnostics and events | Any state |
| Pause (committed work is kept) | Queued or running |
| Raise a limit and resume | Stopped at a limit |
| Resume from the last checkpoint | Paused, cancelled or stopped at a limit. For a document stopped at a limit this opens the limits screen, which explains why it cannot resume as it is |
| Run again with current settings (keeps this result) | Complete, needs review, prepared or failed |
| Cancel (the original is kept) | Queued, running or paused |
| Back to Home | Any state |

"Read the result" shows the first 64 KiB of the published file. "Read what the cleaning changed" shows the text that `librarian changes ID` prints (section 6.3). "Read diagnostics and events" shows the most recent events of the job, up to 60, leaving out records of page geometry.

### 5.3 Limits of a document

A document that reaches its request ceiling, its output-token ceiling or its cost ceiling stops with the status `budget_exhausted`. Its work is kept. It cannot continue until the ceiling is raised, because it keeps the ceilings it was queued with and its counts are never reset.

The limits screen is opened by **r** on such a document, or from its menu. It states which ceiling was reached, and shows for requests, output tokens and estimated cost the ceiling and the amount used. An amount marked "held" is reserved for a request whose outcome the provider never reported; it counts against the ceiling.

For each ceiling that stops the document the screen offers a suggested higher value and "another value", and it ends with "Back". The suggested value is the larger of double the present ceiling and what is used plus a margin: 100 requests; ten times the output allowance of one request; or $0.25, rounded up to a cent. It is arithmetic and not an estimate of what the document needs. A value typed as "another value" may carry `$` and commas, must be a positive number, and is cut to a whole number for requests and tokens. A value not above the present ceiling is refused when it is authorized, with the message "The ceiling was not changed". Choosing one opens a second screen, "Authorize a higher ceiling". It names the document, the old and new ceiling, the endpoint and the model of the document's stored configuration, to which further requests go, and what has been used. Its entries are "Authorize and resume" and "Back"; the selection starts on "Back". Nothing is changed until "Authorize and resume" is chosen.

On authorization the ceiling is raised for that document only and the change is recorded with the document. If no ceiling stops the document any longer, it returns to the queue and the worker is started; it continues from its last checkpoint. Otherwise the limits screen is shown again. Completed work, cached replies and the counts of requests, tokens and cost are untouched. A ceiling can only be raised. The record of each change holds the ceiling, the old and new value, the requests, output tokens and cost used at the time, when, and whether it was authorized in the terminal interface or from the command line. Held amounts are not part of the record. It is shown by `librarian budget ID`, and as an event of the document.

The command `librarian budget` does the same from the command line. See section 6.2.

### 5.4 Parse PDFs

Press **a** on Home. The form reads PDF files and the other formats listed in section 2 of [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md). Parsing needs the workspace, and for PDF files the PDF engine. Reading scanned pages also needs the OCR engine, unless Tesseract is installed, and the local models for tables and headings are files of their own. When required components are missing, **Parse now** offers to return offline or download and verify the missing engines. A missing vision model returns you to the form. Esc during or after installation returns to the form. A completed installation remains available. Press Enter to continue from the completed step.

| Field | Meaning |
| --- | --- |
| 1 Source | A document file, or a folder of documents |
| 2 Destination | The folder for the results. It is created if it does not exist |
| Include subfolders | Applies when the source is a folder. The results folder repeats the subfolders |
| Keep headers, footers and page numbers | Keeps them in the Markdown |
| Plain text: no bold, italic or link markup | Omits inline markup and picture markers |
| Include word positions in the JSON | Adds positioned words, fonts and bookmarks |
| Local OCR | Choose Off or one of six local reading modes (section 6.1). Parse and the CLI use the active configuration, including `--config`, for the Tesseract language. Invalid settings stop OCR before parsing. With OCR off, parsing does not need those settings |
| Find tables and headings with local models (slower) | Reads every page with the page structure models, as `parse --structure=all` does (section 6.1) |
| 3 Parse now | Runs the parser |
| Earlier results (N) | Lists up to 20 earlier results of this workspace |

After a source is chosen in the browser, focus moves to the destination. While parsing, the screen shows the file started last. Esc stops the run after the files in hand; files already written are kept and stay listed under "Earlier results", with the note "Stopped before N file(s) were parsed". The results screen shows the number of files and pages, the elapsed time, the count of each block type, the number of pages by next step, the results folder, the number of files that had been parsed before, any note on a file, and any file that could not be parsed with its reason. Enter on a file shows the first 128 KiB of its Markdown. "Parse something else" returns to the form. "Back to Home" returns to Home. Esc returns to Home from new results and to the form from an earlier result.

The form has no control for page markers. The command `librarian parse --page-markers` provides them. The options `--jobs`, `--timeout`, `--replace`, `--structure=routed` and `--structure=careful` are also on the command line only.

### 5.5 Clean documents with AI

Press **n** on Home. If the jobs to be queued call a model and the provider is not ready, "Queue import" first shows why (no provider connected, a session key not yet entered, or a provider not verified since it changed) and offers "Connect the AI provider now", which runs the provider part of Setup on the quick path (section 4.1), and "Back", which returns to the form. When only the session key is missing, the screen "The API key is needed again" of section 5.1 asks for it instead. An import with "Extraction only" set calls no model and needs no provider. When "Start processing as soon as it is queued" is set, the worker is started as by **q** (section 5.1).

| Field | Default | Meaning |
| --- | --- | --- |
| 1 Source | empty | A file or folder |
| 2 Destination | empty | The folder for the finished Markdown |
| Include subfolders | off | Applies when the source is a folder |
| Create the destination if it is missing | on | |
| Extraction only (no model calls) | off | Turns off copyediting, classification and visual reading for these jobs |
| Body-only Markdown (no title, summary or front matter) | off | Also omits page markers and review notes |
| Start processing as soon as it is queued | on | Starts the worker after queueing |
| 3 Queue import | | Queues one job per file |

Every regular file under the source is queued, whatever its type. Symbolic links are skipped. The destination and the workspace are skipped if they lie inside the source. A source folder and the destination must differ. The destination must be a folder that can be written to. A file of an unsupported type fails when its job runs, and its original is kept. An empty file is refused.

### 5.6 Search

Press **s** on Home. Type the words and press Enter. Every word must occur in the same indexed passage, or in the title. Each result is one passage, so a document may appear more than once. Up to 30 results are shown with the job, zero-based block, title and excerpt. Enter or Space on a result opens its accepted Markdown. **s** opens the source evidence. **f** asks for a quotation or value in the passage and opens its source evidence. **o** opens the retained original in the system viewer from either screen. **i** on the evidence screen opens an image of a recorded region, page or table cell. When there are several, choose one from the list. Cells containing the query are listed first. Esc goes back one screen. The query field retains the search text.

On Unix, disconnecting the terminal closes the interactive process. Background queue workers run independently and continue from their committed state.

### 5.7 Keys common to all screens

**Lists.**

| Key | Action |
| --- | --- |
| Up, Down, Left, Right, Tab, Shift+Tab | Move |
| Enter, Space | Choose |
| Any other character | Add to the filter. Rows not containing the filter text are hidden. The key hints mention the filter only on lists of more than seven entries |
| Backspace | Remove one filter character |
| PgUp, PgDn | Scroll the text above the list |
| Esc | Back |

For Studio confirmations with **N reset**, use the arrows and Enter. The first choice makes no change. N restores that choice. Space and typing cannot select an action. If the warning spans several screens, use PgDn to review it to the end before confirming. A resize resets the selection. Esc goes back.

**Forms** (Parse PDFs, Clean documents with AI).

| Key | Action |
| --- | --- |
| Up, Down, Left, Right, Tab, Shift+Tab | Move |
| Enter, Space | Activate a button, switch a toggle, or browse from a path field |
| Ctrl+B | Browse, when the source or destination field has focus |
| e | Type a path, when the source or destination field has focus |
| PgUp, PgDn | Scroll the text above the form |
| Esc | Back. The form is saved |

**File browser.**

| Key | Action |
| --- | --- |
| Up, Down, Left, Right, Tab, Shift+Tab | Move |
| Enter | Open the folder, or select the file |
| Space | Select the folder currently shown |
| Backspace | Go to the parent folder |
| / | Type a path. `~` stands for the home folder |
| n | Create a folder. Available when a destination or workspace is being chosen |
| Esc | Return through the folders visited, then leave the browser |

Symbolic links are not listed. Folders are listed first. When a destination or workspace is being chosen, only folders are listed. A folder that is created is entered at once. When a source is being chosen, a path typed after `/` may name a file.

**Text fields.**

| Key | Action |
| --- | --- |
| Enter | Accept |
| Esc | Discard the edit |
| Left, Right, Home, End | Move the cursor |
| Backspace, Delete | Erase |
| Ctrl+U | Clear the field |

Spaces are ordinary characters. Home shortcuts do not act inside a field. Pasted text is accepted up to a field length of 16,384 bytes; a longer paste is ignored. A key field shows dots in place of the characters. A list filter holds at most 128 bytes.

**Reading screens** (help, results, diagnostics, messages).

| Key | Action |
| --- | --- |
| Up, Down, Left, Right, Tab, Shift+Tab | Scroll one line |
| PgUp, PgDn | Scroll fifteen lines |
| Home, End | Go to the top, to the end |
| Enter, Space, Esc, x | Close |

A reading screen longer than the terminal shows which lines are in view at its bottom edge.

**Automatic steps.** After completion, **x**, Enter or Space continues. Esc returns to the previous screen and keeps completed results, including engines already installed. See section 4.3 for the effect of stopping each step. After a parse run, Esc returns to the form and the result appears under **Earlier results**.

**Ctrl+S** acts on every screen. Accepted answers and saved forms are kept. An edit not yet accepted, and a key not yet saved, are lost. All queued and running jobs of the workspace are set to paused. The guided tour ends. The program exits with status 0. A running worker stops at its next checkpoint.

### 5.8 The guided tour

The guided tour teaches the interface by running its real screens. It is started by "Guided start" on the welcome screen, by **g** on Home or on the help page, and by "Take the guided tour" in the Setup menu. While it runs, every screen shows a caption, "Guide N of 6", above the key hints.

| Step | What happens |
| --- | --- |
| 1 Your workspace | At the first start, the workspace part of Setup, with a caption on each screen. When the tour is started later, a card names the workspace folder |
| 2 Connect the AI | When the provider is ready, a card says so. Otherwise the provider part of Setup on the quick path (section 4.1), with a caption on each step |
| 3 Choose a document | The "Clean documents with AI" form (section 5.5). After "Queue import", the worker is started if it is not running |
| 4 Watch it work | The live view (section 5.9) of the first document queued in step 3 |
| 5 Your result | The result screen (section 5.10) of that document, when it has finished |
| 6 Home | A card that explains Home and its keys |

Before each step a card states what the step does and offers three entries: the first starts the step ("Continue", "Connect", "Open the form", "Keep watching" or "Finish the guide"), "Skip this step" moves to the next step, and "End the guide" ends the tour. Esc on a card ends the tour. Esc on a real screen leaves that screen as it does outside the tour; the card of the step is then shown again. When step 2 is left without saving, the message line says "Not connected yet." and the card is shown again. A step skipped, or a document not queued, leaves the steps that depend on it out. When the tour ends, Home is shown, and its message line says "Guide finished. Press g to take it again." or "Guide ended. Press g to take it again."

The tour changes nothing that the screens it runs would not change: Setup saves only at its Save screen, and the form queues only at "Queue import".

### 5.9 The live view

The live view follows one document while it is processed. It is opened by **w** on Home, by "Watch live progress" in the document menu, and by the guided tour. It reads the job's record and its events in the workspace database, so it shows the work of a worker started from the terminal interface or from the command line. For a PDF on the fast pipeline, Reading the document shows how many pages have been checked for image text and how many pages the file contains. The worker checks for Pause between pages.

The view shows the status and the file name; the stages of a run, with completed stages marked "✓", the present one "▶", and the present one of a paused document "‖"; the name of the present stage with a bar and, where the stage counts its work, the count done and in all; a sentence on what the stage does; the time since the run began; the requests, requests answered from the cache, tokens in and out, and the cost where prices are known; and the twelve most recent events, newest first, with their time in UTC. Records of page geometry are left out.

| Stage recorded | Shown as | Counted |
| --- | --- | --- |
| `snapshotting` | copy | |
| `extracting` | read | |
| `interpreting` | pictures | |
| `surveying` | survey | sections |
| `editing` | edit | sections |
| `checking` | check | sections |
| `classifying` | classify | |
| `exporting` | write | |
| `cleaning` | edit, named "Cleaning" | passages |
| `recovering` | named "Resuming" | |

While the stage is `cleaning`, the stages survey and check are not listed. A stage the view does not know is shown by its recorded name. When a document is complete, the stages are replaced by "✓ all done", because the record of a finished job does not say which stages ran. A sentence states the outcome of a finished document.

| Key | Action |
| --- | --- |
| p | Pause the document. Shown while it is queued or running |
| Enter, Space | Open the result screen. Shown when the document has finished |
| Esc | Back to Home. The work continues |
| Ctrl+S | Save drafts, pause all work and exit |

A document has finished when its status is complete, needs review, failed, cancelled, stopped at a limit, or prepared.

### 5.10 The result screen

The result screen opens from the live view when a document has finished, and from "Open the result screen" in the document menu. It states the outcome, the published file, the source, the time the run took and the usage, and offers:

| Entry | Shown when | Action |
| --- | --- | --- |
| Read the result | The document is published | As in the document menu |
| Review notes | Needs review | As in the document menu |
| Read what the cleaning changed | An editing record is kept | As in the document menu |
| Where everything is, and what to do next | Always | The published file, the original and the workspace, with what each holds, the keys to use next on Home, and the commands `librarian print ID` and `librarian changes ID` |
| Read diagnostics and events | Always | As in the document menu |
| Raise a limit and resume | The document is stopped at a limit | The limits screen of section 5.3 |
| Back to Home | Always | |

### 5.11 Colors

The interface uses the terminal's own named colors, so that light and dark terminal themes keep their contrast. Cyan marks the program name, the keys and the focused pane; the selected row of the focused list is drawn in black on cyan. Green marks success, yellow a state that needs attention, red an error, and magenta the guided tour. Secondary text is dimmed.

When the environment variable `NO_COLOR` is set to a value that is not empty, no color is used. The selected row is then drawn in reverse video and bold, and the marks and symbols carry the meaning.

## 6. Commands

```
librarian [--library FOLDER] [--config FILE] [--json] [COMMAND]
```

With no command the terminal interface is started. `librarian COMMAND --help` prints the options of a command. Run `librarian gui` for the local browser interface described in section 2.3.

The internal commands and options are hidden from help. `setup-verify` runs the connection check in a separate process. `parse --pdfium FILE` supplies a PDFium library to the measurement scripts. `gui --pipe` connects the Mac app over private input and output pipes. `gui-worker` receives a reviewed selection from its parent and runs that batch. These process connections are internal to the matching build.

| Global option | Meaning |
| --- | --- |
| `--library FOLDER` | Use this workspace instead of the active one |
| `--config FILE` | Use this configuration file instead of `config.toml` in the workspace |
| `--json` | Print JSON in place of text. It changes the output of `rip`, `clean`, `run`, `search`, `passage`, `changes`, `export`, `prompts ROLE` and `parse -o`, and makes `status --watch` print instead of opening the terminal interface. Most other inspection commands already print JSON |
| `-V`, `--version` | Print the program version |
| `-h`, `--help` | Print help |

### PDF Studio

**Optional recovery during import.** For local review, try `librarian --json rip packet.pdf -o packet.librarian --recover-on-failure`. A failed check of covered text or a reading without visible support can start a private OCR pass on the same PDF snapshot. By default this uses the available local reader. To choose one, add `--reader`. With `--ocr off`, this choice applies only to recovery. The original PDF stays untouched.

The failed job **still fails**. Recovery never makes an editable project, approves a transcript, edits another import or counts as a completed job. Look under `failed[i].recovery`. If `status` is `saved`, inspect the new sibling folder (here `packet.librarian.private-recovery`) and its `recovery.json`. Its `totals` include every physical page. Even if all pages have words, compare the print before using any of them. Choose a restricted local folder before starting the import. The temporary PDF and any recovered text are sensitive. On Windows the output inherits access from its parent. Private review is a publication status and supplies no encryption or separate Windows access controls. If `status` is `saved_unconfirmed`, check the folder and its durability before retrying. A secondary failure reports `failed` and a short `code`. An absent recovery entry means no attempt was made.

For a folder, apply the same option to the normal folder command. Processing stays serial between PDFs. A separate `recover` phase can appear on the progress stream. With `--progress`, the final failure summary and private review receipts go to stdout even without `--json`. Drain both streams. If a redirected progress write stalls for ten seconds, the command can stop reporting progress and finalize the failure on stdout. A write already in progress may still reach the consumer. Folder imports need plain output directories. On Unix, a single explicit import with recovery can resolve a directory alias before it starts. Check the physical path in the receipt. The project name itself is never resolved through a link. A `destination` failure can also mean the path is reserved by another input or already occupied. Unrelated errors, existing projects, cancelled reads and failed publications do not request OCR. No existing folder is replaced or silently accepted. If a recovery folder already exists, choose a new destination or inspect the previous evidence separately. The overall exit code remains 1 for a failed job and 130 on interruption. With `--json --job-errors`, pass a single PDF. If recovery ran, the failure object on stdout can include `recovery` with a status and either counts (`totals`) or a short failure `code`. It omits paths, diagnostics and recovered text. The original error code and page, when known, describe the failed import. Interruption and progress errors take precedence and omit the receipt. If an ordinary single import with OCR off fails the visibility check, the job error can carry `private_ocr_retry: true`. This only suggests a separate opt-in attempt. No recovery has run.

**Private recovery from visible pages.** When a PDF fails coverage checks, compare the print in a separate folder. For example, run `librarian studio recover source.pdf -o private-check --page 7 --page 8 --progress`. Omit the page options to read the whole file. `-o` and `--output` name a new folder. Use `--reader auto` (default), `paddle`, `tesseract` (full terminal only) or `vision`, `vision-detect`, `vision-fast` on macOS. `--progress` emits page numbers and counters to stderr. The full terminal command also accepts `--reader tesseract --ocr-language mar+eng` with installed language packs.

The reader uses the full PDFium page on a white background. The command ignores the PDF text layer, keeps the default view and uses local OCR. It holds uncertain surveys, redaction annotations, unsupported overlays and XFA forms. A white rendering records only what the renderer produced. Pages with visible marks but no recognized words have a separate status.

For an AcroForm page, the reader may return a `partial` reading outside form areas. It covers every widget rectangle with a margin before OCR, even hidden widgets. The remaining pixels must agree between the display and print views. Ambiguous positions, missing appearances that change those pixels, too many fields or no readable words outside the fields cause a hold. Words touching a covered area are omitted. This can also hide ordinary print. The Markdown lists individual words at their positions. Do not combine them into claims, names, totals or sentences without checking the original. The word evidence lists omitted rectangles in `omissions`. Never use this to certify a redaction or to recover field values.

Start with `REVIEW.txt` for a list of physical pages, readings, omissions and holds. It contains no PDF or OCR text. Earlier folders can lack the index. Open `recovery.json` for the complete record. For each recognized page, compare its `page-000007.md` and `page-000007.words.json` (example for page 7) with the original. Boxes use points from the top left of the displayed page. Optional confidence comes from the reader. Each output member has a byte count and BLAKE3 digest. Page text and word evidence share a 4 MiB limit per page and 128 MiB across the job. Use `studio recover-schema` for the manifest, evidence and summary schemas. A nonzero `rejected_strips` count records rejected detector proposals. It can include non-text marks. A null count means the detector did not report this evidence.

During private recovery, Paddle can look again when its first search found no text regions and the same page pixels allow a closer view. The page record then includes `after_empty_detection` with both detector sizes. A null proposal count means the closer search did not finish. Any words from this retry are fragments for inspection, even on a page with no form fields. The totals `empty_retries` and `retry_fragments` count the attempts and the partial pages they produced. They are subsets of `requested` and `partial`. Do not add them to the page count.

On a failure at the `accounting` stage, inspect the optional `accounting` record. A word index starts at zero. A box outside the page can explain why a reading was withheld. The diagnostic supplies no word text. A failed or held page must remain distinct from a white render and a search that returned no text.

Recovery accepts up to 65,536 physical pages. The hidden `.librarian-private-recovery` marker keeps these folders out of recursive import, batch ripping and parsing. Keep the folder outside bulk input trees. An explicitly selected file is still readable. Standard output contains counts and a review flag. Exit 2 means at least one requested page returned only fragments or no reading. The summary counts partial pages separately from recognized pages. A reader startup failure records `reader_unavailable` and suppresses further startup attempts in this run. A failure on a page after startup allows another attempt on the next page. The manifest distinguishes skipped pages, white renderings, OCR with no text, holds and failures. Use a new output folder for each run. Even on exit 0, keep the folder private and compare with the original. Different PDF viewers can show different layers. This command cannot certify redaction, approve an export or clear a hold on any project.

**Text decoding.** `rip` and `studio inspect` list `replacement_character_pages` for visible transcript blocks and cells. `studio transcript` and `studio export` accept `--fail-on-replacement`. It stops publication if the selected output contains U+FFFD. Export checks the selected edition. Correcting or hiding a block can clear the warning. An intentional U+FFFD also triggers it. Check the source for omissions and wrong letters even when the list is empty.

**Printed changes.** On import, Studio compares whole words with drawn lines, colored areas and supported visible annotations. It skips this check above two million potential comparisons. Markdown uses `<s>` for a strike, `<u>` for an underline and `<mark>` for a highlight in prose, headings and lists. These marks record appearance. Compare the PDF before accepting changes. Table cells use the same three tags in the transcript and the reading copy. Picture descriptions and fenced code have separate renderers.

**Missed lines in scans.** A full page scan with accurate Apple Vision can retry up to two isolated groups of three or more lines on the same image. Each accepted word has its own coordinates and `reread` set to `true`. Ruled regions, small labels, partial lines and faint print may still be missed.

**Marked text in Blocks.** The list labels text with a detected strike, highlight or underline. Read block uses terminal styles to show the marked words. In a table, Read block shows marks beside the cell address. It also marks the compact grid when every cell matches the saved text. In Edit text and Correct cell, the title identifies the original mark. On a terminal that supports the style, the original letters keep their marks as you type. Inserted letters have no printed mark. Compare the original page before saving a change.

**Inspect a reading in Studio.** A dashed outline shows keyboard focus. A blue card highlight means Studio found the position in the PDF. For an unresolved pair, **Page shown** confirms that position. **Unaligned** means Studio lacks a reliable match to editable text. Compare both readings with the page. **Mark inspected** removes the pair from **To inspect** and leaves the saved text unchanged. Use **Reopen** to return it to that list. In the document list, **Accept checked** includes questions you checked in other views. Use **Page N** to isolate editing questions on one PDF page. In this view you cannot accept changes while any checks fall outside the selected page and filter. Choose **All pages** to return.

A hidden OCR layer can place a small raised character above its line. Studio uses the two adjacent words and the printed position to place it. A raised dot or ring in scanned prose can carry a `raised_mark` finding with its page, passage and original word slot. Focused rereading can spend a spare check on a detailed crop when the page's overlay survey permits it. A separate one-to-three-digit reading between the same two printed words stays in the evidence for review. Check the original before editing a note number. No number is inferred from another part of the page.

A long-lived editor retains the identity of the project directory and block map on macOS and Linux. The writer stages journal records under the lock, rechecks dependent records, installs relative to the held directory and checks the installed identity. On other platforms the checks depend on paths and metadata. Use private local storage with cooperating writers. On an uncertain save, check what reached disk before retrying. See [Studio sessions](STUDIO_SESSION.md).

For a service authenticated by bearer token, `Backend::decision_cache_mode` returns `Off`. Neither a service address nor a caller-provided revision identifies the account. OCR caching is independent. The review and proposed edition still contain the results. Protect them as copies of the source.

A short ruled header can apply to numeric records immediately below it. Studio checks column boundaries and full rows before combining them. Matching cell backgrounds can identify a wrapped label or a blank upper heading, even if the cells appear white. Studio reports the combined table as layout evidence. It preserves the original word positions and printed dashes. Check the separate page blocks when a report continues on the next page.

A focused reread uses the document vocabulary even when the operator selects specific pages. Unselected pages and pages protected by edit history do not compete for the crop budget. Scanned prose and missing native characters get priority. Short contents lines without a usable page number can use the remaining space, until that page already has six crops or the pass has added 24 contents crops. A successful reading or a no-text result covering the end of the entry prevents rechecking that location.

For a table with horizontal rules and right-aligned numbers, Studio can infer columns from repeated observations. The header must agree with those columns. A shared unit can span several of them. A separate title or note remains available to the page reader. The same word indices back each recovered value.

For table exports, Studio preserves a measured raised digit suffix as `<sup>` only when it can replay the cell exactly. A journaled replacement takes precedence even if it repeats the original wording. The plain cell text in the project remains the editor’s input.

The ruled table reader checks for repeated numbers in the drawn columns before expanding tall bands. It can project an interrupted divider through a heading only when the individual labels align with the figures below. It reuses the original source word IDs and keeps higher heading groups intact.

After expanding tall bands, the table reader can recover repeated numeric positions across stacked panels on the same page. It requires complete rows in every panel, keeps the original ruled cuts and rejects overlapping or ambiguous assignments. The editable map and both Markdown projections share the result.

In the horizontal-rule reader, a short band needs additional column evidence and an aligned heading for every measure. Exclude catalogue identifiers with repeated dashes when identifying measurements and preserve numeric label suffixes across a clear shared gutter. Retain a standalone `x` only with numeric support for its slot.

After the normal scan budget, repeated three-word sequences can use unfilled positions in the supplemental allowance. The survey stores at most 20,000 candidate frames. It uses consecutive source slots, rejects ambiguous witnesses and returns page and word addresses. An extra crop includes at most one neighbor on each side of the word in the same line segment. A lone word can receive extra vertical space. The planner skips overlapping areas and keeps the prior order. The reader preserves the suspect slot alongside each additional crop. Only one observation with reciprocal box centers and no second embedded word center can enter the ordinary evidence checks. Its spelling must be familiar and close to the source. The phrase itself never supplies a proposed reading.

The import checks word boxes against pixels under filled shapes, including late page backgrounds. Before publication or model use, Studio opens the original PDF to check active native readings and their displaced native alternatives. That requires local PDFium even for text-only output. A pass can be reused only within the same process and project with matching source, base, geometry, word positions and hidden flags. A failed check leaves the project intact.

Studio benchmark reports carry the internal copy setting and document and page counts for each split. A scorer reading a report without the setting requires a fresh run.

Studio reports detailed source, model and publication work through `Project::check_publication_with_progress`, `clean_with_progress` and `publish_with_progress`. The original `clean` callback still receives the same `Progress` counters. New callers can use `JobProgress` for choice counts with an optional `PublicationStep`. The callback can stop publication before commit by returning an error.

Private inspection status covers eligible pairs in `ReviewSheet::unresolved`. Use `unresolved_index` to join a pair to the sheet before sorting for display. `alignment.unresolved_indices` describes a separate property of those same rows. A change to the owning block can invalidate the inspection. In the terminal press `u` for Evidence, then `i` on an eligible pair. The CLI form is `studio inspection PROJECT --revision R --plan-id P --mark-revision M --stamp S --pair-id I --status reviewed|open [--edition FOLDER]`. Obtain the pins from `studio plan PROJECT --include-alignment` with the same optional edition. See [Private OCR inspection](STUDIO_SESSION.md#private-ocr-inspection) for the sidecar and error handling.

Focused rereading can check a scanned row that starts within the leftmost 6% of the page. The first token must have an opening bracket followed by at least three letters, with no closing bracket in the row. The first run must contain another word. This check shares the existing allowance and runs after spelling probes. It can add a single conflicting observation for the first word only if an independent reader returns the exact remaining letters. The normal placement and review checks still apply.

Studio checks printed contents against headings in scans. It requires an exact title, at least three distinct page numbers supporting the same offset and a reliable indentation level before changing an existing layout heading. Edited, numbered, declared and top-level headings keep their levels. Long dotted leaders can appear as an ellipsis in the reading edition. The transcript keeps the dots.

The session summary reports `pending_ocr_pages` using the same placement test as Export and a nullable `reading_hold` for unsupported source references. A reading hold blocks derivative Markdown, review plans, accepted selections, cleanup, publication and reread of the affected view. Reread also checks the unedited base. Inspect pages and restore history locally. Import `source.pdf` again to obtain a fresh map. A sensitive-copy override cannot bypass this check. Existing Markdown files remain unchanged.

A resident session can retain the ordered bookmark keys and pins of its last successful plan up to 16,384 questions. Mark requests matching both pins reuse those keys. The project still checks the current source, map, history and bookmark stamp under lock. A fresh plan with independent checks drives acceptance. After an acknowledged mark without an attached edition, the Mac app updates its local marks and stamp. Attached decisions are reloaded from the receipt.

The [Mac workbench](STUDIO_MAC.md) uses the restricted CLI for workspace sessions and background work. Its native shell and bundled web interface live in `apps/librarian-studio`. For build inputs see [offline packaging](STUDIO_OFFLINE.md#build-the-mac-app).

Pin `studio image` to a displayed revision before staging an image. Review shows the saved decision origin and the current selection separately. The restricted Mac CLI can monitor a host pipe for background publications with `--watch-host`. See [stopping and resuming](PDF_STUDIO.md#stop-and-resume) for supported commands and the publication boundary.

Press **v** on Home or run `librarian studio desk`. [PDF Studio](PDF_STUDIO.md) works in portable project folders. It does not queue library jobs. Use `parse` for standalone layout files and top-level `clean` for the library workflow.

```
librarian rip book.pdf
librarian studio inspect book.librarian --page 1 --words
librarian studio reread book.librarian --plan-only
librarian studio desk book.librarian
librarian studio export book.librarian -o reading --text-only
librarian studio verify reading --project book.librarian
```

`rip` needs PDFium. `--pdfium FILE` selects it explicitly. The default output replaces `.pdf` with `.librarian`. For a folder use `librarian rip PDFs -o projects --recursive`. The destination parent is required and `--recursive` includes subfolders. `--progress` writes JSON progress to standard error.

| Task | Command |
| --- | --- |
| Read missing raster text during import | `librarian rip book.pdf -o scan.librarian --ocr missing --reader auto` |
| Check selected regions in a new project | `librarian studio reread book.librarian -o checked.librarian --mode focused` |
| Plan local OCR for likely text in unread images | `librarian studio reread book.librarian --mode selective --pages 1,3 --plan-only` |
| Plan layout and table inference from existing words | `librarian studio reread book.librarian --mode structure --pages 1,3 --plan-only` |
| Replace selected pages from visible print | `librarian studio reread book.librarian --scan-pages 12,20 --plan-only` followed by `librarian studio reread book.librarian --scan-pages 12,20 --output child.librarian` |
| Inspect extraction problems or compare readings without a model | `librarian studio findings book.librarian`, `librarian studio plan book.librarian`, `librarian studio review book.librarian` |
| Publish a reading edition with local images | `librarian studio export book.librarian -o illustrated` |

In the terminal choose **Reread locally → Selective** or **Reread locally → Structure**. Enter comma-separated PDF page numbers starting at 1 or leave the field blank for all eligible pages. Selective asks for a local reader and can leave images unread. Structure uses installed models without OCR and rejects `--reader`.

`--plan-only` loads no engines and writes no files. Check `protected` for pages skipped due to edit history or sensitive content. Selective lists OCR work in `pages` and `regions`. Structure lists candidates in `structure_pages` and skip reasons in `structure_skipped`. Replace `--plan-only` with `--output copy.librarian` outside the original project. Both modes leave the input unchanged and retain every page in the child. In `reread.json`, the top-level `structure_pages` lists processed pages when present.

Studio can classify a scanned title at the bottom edge as a footer when established footers on both sides support it. Check the transcript for running matter omitted from the reading copy.

A printed price column can continue below the item grid. The native reader checks the closing rules, aligned labels, currency signs and column edges. When the evidence agrees, the item headings stay over their own columns and a separate two-column table holds the summary. Its first amount is data. A blank amount stays blank. The final open row requires two borders ending together at a plausible row height. Labels must have space to their left and align with the prices. Empty spacing rows after the last item may be omitted.

Across a page break, the parser can recognize a numbered schedule even if the opening record looks like a column label. It requires three consecutive numbers on each side, two more text columns in the opening record and compatible page and column positions. The schedule keeps its original header. Each record retains its page and source cells.

On native pages without layout proposals, the parser checks numeric rows against the drawn columns before using whitespace to infer a table. For a ruled heading above unruled rows, each record must fit the leaf columns. The reader stops at a full-width separator and declines ambiguous leaf headings. An enclosing frame may surround the whole table. A competing grid, an overlapping figure or an unassigned readable word can prevent the join. When full-width backgrounds cover every row below a ruled header, the reader can use the backgrounds to separate records in a tall cell. The boundaries must agree with the drawn columns and cell edges. Each row needs a label, and two rows must show separate numbers in one original cell. With two levels of ruled headings, a period can stay over several columns when distinct years span the same repeated measures and all words fit the painted rows and heading cells. A single year can also span two distinct named measures when the PDF paints separate rows and both columns carry figures together. A section label can occupy its own row with both amounts blank. The reader can restore a raised number after a short native cell label when the number and label came from the same line and no column rule separates them. A numeric label outside a dated group cannot establish a measurement. The reader declines to split the background bands when a wrapped label or multiple separated amounts conflict with the proposed rows. A repeated heading can be removed across a page break only when the heading rows form a prefix. Data between section headings stay in the reading copy.

For managed engines, `engines install` stops on an unrecognized or missing archive checksum in an existing manifest. Keep that engine folder and move it aside before reinstalling the pinned version. The installer can still update recognized versions listed for upgrade.

For printable PDF widgets that the form survey skips, the parser records the count in the page’s routing reasons and raises the route to at least review. This identifies a possible omission. It does not reconstruct the missing appearance. The positioned page record includes `omitted_printable_widgets` when the count is positive. Library extraction also records a finding for that page, even if it has other OCR reminders. Reimport the original to use the revised survey. Studio inventories overlays separately. Pixel-only reading does not run the survey.

Use `studio forms PROJECT [--page N] [--revision REV]` for the original PDF widget inventory. `studio forms-schema` prints the report schema. Only `studio forms PROJECT --page N --include-values` requests stored data. Keep this private output separate from exports. Compare each value with the page image. Studio does not edit PDF form fields or verify signatures.

**Printed captions.** `studio forms PROJECT --page N --captions` adds tentative links between original text or choice controls and isolated printed labels. `caption_hint.word_indices` refers to zero-based words in that page of the original `blocks.json` input, bound to `base_blake3`. `placement` describes the label relative to the control. The default report keeps `librarian.forms.v1` and its two placements, `left` and `above`. Add `--schema-version 2` to `studio forms` and `studio forms-schema` for `librarian.forms.v2`, which also supports `below`. Check the report’s `schema` before processing hints. The original validator accepts any version string. Both readers check all three positions for competing labels. Choosing a version never enables `--captions` or `--include-values`. A `below` hint requires a centered caption beneath an isolated horizontal line in the page layout that fits the blank. A line in the layout can be faint or broken on the rendered page. A caption between two controls can belong to either, and a heading over stacked fields can apply to the whole column. Studio withholds ambiguous hints. `caption_status` reports whether the page was inspected. An inspected page may yield no links. A split label or a nearby checkbox or radio option can make a link ambiguous. Crowded, covered or unsupported material can also prevent a link. The report never adds fields to ordinary tables or edits printed text. Stored values still require a separate `--include-values` flag. Check each link against the original page.

The inventory counts widgets, including repeated instances of a shared field. `index` is the original zero-based PDF annotation slot on that page. The page number starts at 1. A missing rectangle, incomplete survey or omission is an inspection finding. A complete inventory does not establish value coverage. Value output is limited to 4,096 UTF-8 bytes per text field and 65,536 bytes on one page. A request for a changed revision stops before the report.

In the Mac app, **Reread** opens **OCR or Structure…**. Choose a mode and page range. **Review plan…** lets you inspect work and exclusions before choosing a new destination. **Show page in original** takes a listed page number. Reopen Reread on the same revision to review those settings again. **Save new project…** runs Structure. **Create OCR copy…** runs Selective or another regional OCR pass. **Save scanned copy…** replaces selected pages. **Open page in copy** checks the saved result before opening it. A failed job may leave a folder to inspect in Finder.

Every reread copies the full PDF. Its raw transcript can include text from before manual edits. Keep the copy private. Every child with retained PDF readings uses PDFium to check for later fills. This includes pages outside the work plan and saves with no OCR work. Scan replaces the selected pages with new readings of rendered pixels. If the check fails, inspect `source.pdf` and import a new project. Saved inspection IDs in `inspections.json` carry over. Only matching pairs appear as inspected. `studio clean --reread` includes `detached_pages` in the result when a continuation was removed.

During `studio reread --progress`, the `saving` step has no page number. Wait for a successful exit before using the new project. With `--json --job-errors`, `refinement_check` and `protected_continuation` include the one-based PDF `page` that blocked the copy.

After any reread, check `detached_pages` in `reread.json` or **Check page breaks** in the desk. These list pages where a paragraph or table lost its continuation. The list can include an earlier page outside the selection. If detaching would change a protected page, the reread stops without publishing a child. Studio omits the field and the message when no link was removed.

In the desk, choose **Reread locally → Scan pages**. Use one-based PDF page numbers. The CLI option `--scan-pages` excludes `--mode` and `--pages`. Check `protected` in the plan. Edit history including undone edits, covered text, redactions or incomplete annotation checks on a selected page stop the request. In the child, scans replace all text, links and outline entries on those pages. The original PDF remains intact. `--no-cache` avoids writing OCR results in the parent. Check `words_replaced`, `words_added` and any `scan_no_text` pages in the child’s `reread.json`. A scan without words requires visual inspection. A mixed project cannot serve as an independent scan with `--against`.

The Mac client requests a revision-bound plan before a selected OCR job. It shows protected pages and requires an explicit selection for replacement scans. The Focused plan also tells Clean with AI when to offer existing readings by default. See [the Mac guide](STUDIO_MAC.md) for the selection limits, system check and stop behavior.

The clean audit retains `coverage` and an optional `cached` flag for each completed comparison. A reader checks the labels against the saved totals before exposing them in `origins`. Manual choices and incomplete replies have no cache label. These fields do not affect selection, scoring or the plan ID.

`studio check-held PROJECT --edition EDITION` compares unmarked, single-word holds to the printed pixels of eligible pages with the same reciprocal geometry and conflict checks as `studio plan --against`. It reads each eligible page once without using model responses or OCR caches for the comparison. It skips sensitive pages and keeps counts for noncomparable questions through explicit per-question states. Only a human can decide. Use `--plan-only` for scope and pin `--plan-id` and `--mark-revision` together to detect stale work.

If both possible selections would be held for a source check, `studio clean` skips that comparison and leaves the question open. `coverage.inspect_source` counts these questions separately from eligible comparisons and manual-only questions. `review.json` records `unscored` as `both_require_review`. The saved assessment has no model preference. The session origin is `inspect_source`. Unmarked questions appear under **Held for review** and in the default `studio check-held` scope. Clearing a prior human mark reopens the source check when both choices still require inspection. The saved assessment stays intact.

In `studio check-held` reports, a `no_distinct_match` result can carry a `reason`. The value `matches_current` means the OCR word matched the current text at a reciprocal, conflict-free location. The location uses the zero-based `original` and `optical` word slots. The value `ambiguous` includes conflicting or overlapping readings. The value `unlocated` means no usable position or counterpart. A nearby split fragment can prevent a match. This check uses the measured ink of upright words when available. A missing sighting stays unlocated even if the source already records a conflict. An older result without this field is unresolved. Repeating the same OCR reader does not independently verify the word. The command never accepts a change.

In the Mac review panel, **Held for review** runs `studio check-held` for withheld preferences and questions that need a source check before inference. **Manual checks** adds `--manual-only` for unmarked manual questions within the attached edition. Each action uses the chosen local reader. The host requires the corresponding report schema. The panel checks the full set of original question numbers, pages and any linked source word before displaying either report. Each group retains its own results until the sheet changes. The panel links disagreements to their original source words. Both readers must locate a word. Missing or ambiguous evidence never counts as a disagreement. Two readings outside the choices must both fit the display limit and differ to qualify. The host validates the source digest, project revision, plan ID, marks and actual reader before showing the result. A second check can be compared with the first on each card. A third reading can be shown privately. A check without eligible pages runs neither reader. The optional Paddle action requires `ocr.paddle.assets_present` from the bundled CLI. No check applies an edit or saves a mark.

Index references share the contents reader’s crop budget, page selection and protected edit rules. A one-slot OCR conflict can reach page-number review only with a matching printed region, neighboring evidence and consistent geometry. These choices require a person and stay out of local model scoring. For a newly resolved OCR match to an existing manual index choice, the bookmark key retains the original reading, position, proposed number, context and support. The new plan still carries the OCR slots and invalidates old approvals.

Pass `--json --job-errors` before a single PDF `rip` or `studio doctor`, `image`, `recover`, `reread`, `check-held`, `check-numbers`, `clean`, `verify` or `export` to request a short failure code. The flag leaves normal results unchanged. On a job error, check the exit status and read `error_code` from the `librarian.failure.v1` response. `doctor` can return its usual inventory with status 1 if PDFium is unavailable. Keep argument errors and progress messages on a separate stream. Folder imports use the ordinary `--json` option alone.

On linked, equal-sized pages from different originals, two pictures without text can share a place in the comparison when the same crop occurs exactly once on both pages. This keeps an inserted paragraph from moving a comparison to the next logo. The position does not identify the artwork. Inspect changes to the source pixels and check tentative page links.

Studio checks whether later drawing operations hid a text object. A set of closed, unstroked shapes can share one large bounding box. The reader checks the individual shapes before spending its pixel budget when it can verify the entire path in page coordinates. The check uses the full rounded preview window, including its four-pixel margin. If geometry or raster inspection exhausts its budget, a single `--json --job-errors` import stops with `cover_budget` and a one-based `page`. Inspect that page in a private copy of the original. This check cannot certify a redaction.

**Text marks.** For paired blocks or cells with identical text, `studio compare` reports `text_marks` when a strikeout, underline or highlight differs in the saved readings. Each side includes the same half-open UTF-8 byte range and `marks` booleans for `strikeout`, `underline` and `highlight`. Overlapping spans are combined. These differences address the projected reading and make no claim about original word slots or author intent. Inspect the source before relying on a cancellation. Changed wording and unmatched grids require separate review. In the terminal open **Text marks** to see both sides.

`studio compare LEFT RIGHT` reports up to twelve disjoint locations per changed page pair on the original unaligned raster grid. Each location includes a half-open pixel box, a rectangle in PDF points from the top left, and a changed pixel count. An unchanged band can separate two locations. Every changed sample counts once across locations, including marks at the page edge. An incompatible grid has no pixel count. The report also identifies up to 24 matched pictures per page with changes inside the same original crop, plus a count of further matches. These counts can overlap. Stamps, fields and overprinted text can change the rendered crop even if the embedded image did not change. Use `--interactive` for the terminal view.

In a scanned table of contents, a page number that jumps backwards can prompt a focused reread. The two neighboring entries and matching headings must locate a unique destination. Studio checks the last printed number and its adjacent label in the scan. A matching optical reading can offer a missing digit or a page number split into two pieces for manual review. The predicted destination alone supplies no text. The check uses only remaining crop capacity and leaves the rest of that line untouched.

On macOS or Linux, run `studio verify-kit KIT --sha256 HASH` from a trusted installation to check a separate Mac Studio kit. Use the root folder containing `SHA256SUMS` and the independently approved SHA-256 of that file, in hexadecimal. Studio compares the inventory with the exact paths and bytes found in the copy. It refuses missing or additional entries, links, special files and commands without execute permission for the current user. It prints the inventory digest, file count and payload bytes on success. A mismatch stops verification. No program from the copy runs. The check covers the packaged files at read time. Verify the publisher, external models, licenses and runtime behavior separately.

**Printed index subjects.** Focused rereading can spend a spare crop on a damaged first word of a scanned index entry. It checks a single word against the print and looks for the spelling on another unprotected page in the same document. A matching reading is a manual choice. The check cannot change a neighboring subject or a page number. A single slash between two terms does not trigger the check. The current rule covers Latin words made of ASCII letters with stray carets or a pair of slashes. Other readings can still need manual comparison. At reread time the supporting occurrence must be a complete visible word outside edit history and sensitive pages. A joined fragment or a word generated by a model cannot supply that support. An inconclusive crop can be tried again. A retained alternative records what was read at that time. It remains a private manual choice even if the supporting passage is later edited.

**Link destinations.** The layout keeps the original annotation. Markdown can link a label to a document anchor, web address, email, FTP address or telephone number. Other targets and addresses containing control characters contribute only the printed label. Delimiters in a target stay inside the exported link.

**Checking edited table references.** A raised note next to a date can look like part of the year in plain text. The editor stores the literal text. Export can preserve a measured suffix if the complete source word, its position in the table and its printed mark still agree. Retyping that word, even identically, removes this evidence. Compare the Markdown and the original PDF on the pages in `uncertain_reference_pages`. Check `studio inspect` for the transcript, or the export response and `receipt.json` under `coverage` for the selected edition. Pass `--fail-on-uncertain-reference` to `studio export` to stop before publication. This check covers edited table cells with recorded positions. It cannot discover markers absent from the extraction or decide whether a note applies to a revised value. Earlier receipts may omit this check.

In the Mac editor, retyping a cell exactly can leave the original grid on screen. This preserves the printed cell positions when all edits match the original text and the table is in its original place. The edit still counts in history. A raised digit visible in the PDF can still need a reference check in the export.

To locate the cells, use `studio inspect PROJECT --page N --revision TOKEN`. The optional `table_reference_checks` object maps each affected table ID on that page to a `scope`. For `cells`, the `cells` array lists zero-based [row, column] pairs at their physical top-left addresses. For `table`, compare the whole table because a precise address or the original history is unavailable. This includes running material in the transcript. Reopen the page after any change. In Blocks, press `t` to select a visible table or cell on this page. The interface counts rows and columns from one. Selecting a cell leaves the warning in place.

**Restore one edited cell.** To undo a cell correction without losing later changes elsewhere, open the table and choose **Restore original cell**. Enter the one-based row and column of its top-left corner. Compare the current and first extracted readings. Confirming restores the entire cell, including any measured raised or lowered digits. Even identical text can have different formatting. The first extraction can contain mistakes. Check it against the PDF. In Mac Studio, choose **Check reference** and **Compare with PDF…**. When available, the comparison shows the PDF at the original word locations above the two readings. Choose **Cancel** to keep the edit or **Restore cell** to replace it.

To do the same from a patch, start with a fresh `studio template PROJECT`. Use a change such as `{"op":"restore_cell","id":"p1-e2","row":3,"col":0,"before":"current cell text"}`. Use the real table ID and exact current text. Patch addresses start at zero. This action accepts no replacement text or style. It requires an edited cell whose first reading can be recovered from the active journal. It preserves unrelated edits and can itself be undone. Applying the patch creates a new revision and clears Redo. Older binaries cannot replay this operation. Keep a compatible reader with the project.

**Checking earlier edits.** An older edit may have changed a struck, underlined or highlighted passage without recording precisely which letters survived. Studio preserves the saved reading. The desk points to affected pages before export. Check `legacy_mark_pages` in `studio inspect` for the transcript, or in `studio export` and receipt coverage for the chosen edition. `studio export --fail-on-legacy-marks` stops before writing. The advisory follows the active edit history, including table cells. Compare those pages with the PDF. Undo an uncertain change and reapply the selection in the current editor to record exact ranges.

**Editing marked text.** The terminal and Mac editors record which letters survive a change. A JSON patch for `text` or `cell` needs an `edits` array whenever the current paragraph or cell contains a printed underline, strikeout, highlight, bold span, italic span, superscript or subscript. A block's overall heading weight alone does not require ranges. Selecting the first of two identical letters can leave a different style than selecting the second. Include the selection even when `before` and `after` are identical. To leave a reading untouched, omit that change. Earlier journal entries retain their original behavior.

Use 1 to 16,384 ordered replacements. For each replacement, `start` and `end` are UTF-8 byte offsets in `before`. The field `new_end` gives the end in `after`. Both ends are exclusive. The new start follows the unchanged bytes since the previous replacement. Every offset must be a character boundary. Ranges cannot overlap. A replacement must delete or insert at least one byte. Retyping identical letters removes the original marks from those letters. To keep the marks, undo the replacement. In edited passages and cells, an unmarked space between two marked letters also interrupts the mark in the exported Markdown. All bytes between replacements and after the last one must match.

**OCR orientation.** With the optional quick PaddleOCR reader installed, a complete line read while choosing a direction can supply the first recognition result for that same line and direction. The reader discards these results after the image. Cropped samples still require a full read. All lines go through the usual script and confidence checks.

**Verifying saved decisions.** Both standalone verification and project replay check a decision against its recorded manual review requirement, bookmark and any held or skipped comparison. A later change to a live bookmark does not rewrite that history. A matching exported pair alone cannot prove that its questions came from the current project or that a model read the page correctly.

**Checking a proposed correction.** When you accept a reading, Studio records the exact letters you selected, even in plain text. This keeps the other occurrences of the same word tied to their own places on the page. New AI proposals list every changed block in `review.json` under `range_blocks`. Both the receipt and the review set `selection_scope` to `all`. The receipt also sets `review_ranges` to true. For an earlier review without a scope, project verification reconstructs the original selection rules for underline, strikeout and highlight. Verification compares the list with the patch and checks each recorded replacement against the review. With the project open, Studio uses the same source plan to validate the saved questions and rebuild the proposed edits. After checking the files, Studio rechecks the edit journal and reads any review bookmarks under a shared project lock. A changed journal requires a fresh verification. New bookmarks affect the reported review status without rewriting earlier decisions. Only older pairs without either field can use the old range-free comparison. Keep the original receipt digest separately to detect replacement of an entire edition. In Mac Studio, click or focus the receipt digest to select all 64 characters, then press **Command-C**.

**Splitting after a correction.** The source PDF can print the same phrase twice. Removing one copy and pasting another can restore the spelling while moving the surviving words. Studio checks which original letters remain before it assigns word boxes to a new paragraph. If that link is uncertain, undo the correction and split first. The original journal stays readable.

**Match the Vision helper.** Install the CLI and `librarian-vision` from the same build. Detect language requires macOS 13 or later. The CLI checks a versioned detection reply before accepting words or saving an observation. It skips older detection cache entries. Reopening a saved project still works without the reader.

**Reader history on reopen.** `blocks.json` and the Studio inspection summary list `page_readers` in PDF page order. Each entry identifies the most recent local OCR reader for a page or a region of it, including a cached reading. Existing words can come from an earlier pass. The index-letter check records its reader separately. Older projects without these records still open.

**Reread a multilingual project.** On Mac, `studio reread` keeps language detection for the whole request if any selected page last used it. The terminal highlights that choice. The Mac app suggests detection for projects with any such page. You can change the reader before starting. In the CLI, `--reader auto` explicitly uses current automatic selection, including on another operating system. Structural analysis uses no OCR, and single-letter index checks keep their own default. No stored setting selects an external executable.

**When the source disagrees.** The model skips dictionary-only suggestions with no confident support in the document. It also skips weaker spelling guesses on words that have conflicting OCR evidence, even when that conflict could not be aligned for a direct comparison. These questions remain open for inspection. When a separate scan differs from both choices, the terminal leaves that item out of bulk selection. You can still inspect the source and choose individually.

**Spacing in edited tables.** If the original grid was too large or inconsistent to track individual replacements, the Markdown export treats the edited table conservatively. A new space between marked words stays outside the underline, highlight or strike.

**Evidence for repeated headings.** Repeated display groups need two headings with matching type sizes and faces before the parser expands numbered sections. A short list marker needs a separate numbered label above it. Signature blanks cannot supply a heading match.

**Read a sheet of slides.** When a sheet has separate landscape frames in aligned rows, Studio checks the order of the PDF's own visible words. If they fill each frame in row order, Studio reads one slide at a time across the sheet. Shared table borders, unrelated text outside the frames, and conflicting word order leave the usual layout analysis in charge.

**Read without repeated terminal redraws.** The Blocks list, static menus and input fields wait for keyboard or window events while you read. Resizing refreshes the layout. Live progress displays keep their own refresh cycle.

**Keep a centered ending with its sentence.** On a sheet of framed slides, a short bold line can finish the centered sentence above it. The native reader checks the shared type size, spacing, center and sentence boundary before joining the printed words. It keeps emphasis inside the sentence and preserves separate bullets, opening titles and named destinations. Overlapping frame rows, crossing table rules and detected tables or forms keep the ordinary layout path.

**Read a scanned case caption in two parts.** A line of repeated closing marks beside party names can look like a table. For unruled OCR regions with a short identifier at the side and blank lines on the separator, the reader keeps two paragraphs in print order. The original words, closing marks and source locations remain available. Explicit cell assignments and recurring columns of values keep their table structure.

**Keep a joined word in one weight.** When a line-end hyphen disappears and the scan reader disagrees about bold across the break, the reading copy omits that uncertain emphasis from the joined word. The source map keeps both observations. Printed revisions, links, italics and native mixed-weight lettering retain their own evidence.

**Slide boundaries.** When all the text on a sheet belongs to separate framed slides, each frame ends its own reading sequence. A lowercase opening on the following slide or page cannot pull the last paragraph across the border or remove a trailing hyphen. Blocks of code can still join within one slide.

**Damaged typefaces in multilingual Parse.** For a text page dominated by one failed left-to-right font mapping, the reader can select an installed Tesseract language using the printed script and the original word positions. The specialist uses the same page mapping as explicitly selected OCR. A second damaged typeface can contribute individual words if its own script and positions agree. Low-confidence or ambiguous matches keep the source text. This choice requires coverage of the damaged boxes and matching digits at the same positions. An encoded suffix can hide a decimal point or a percent sign. A change to such a reading requires a second observation at another scale. A fraction glyph repeated inside several different strings on the failed typeface can be a letter code. Inspect those substitutions too. This is a consistency check. Both reads can be wrong. If a check fails, ordinary page recovery remains available. Use the layout JSON to inspect excluded text and compare every value, sign and unit with the PDF.

**Related languages on mixed pages.** When two typefaces use different scripts, one script can have several installed language packs. Multilingual Parse can try one additional reading. It must reproduce every accepted word at the same position on both typefaces. It can supply a confident word only at a weak, uniquely matched position on the affected typeface. The source and both proposals must be free of numbers at that position.

**Select OCR packs for a batch.** Use `librarian parse report.pdf --ocr=tesseract --ocr-language mar+kan+eng --json` to choose installed Tesseract packs in priority order, even with the bundled reader installed. Omit the language list to use `processing.ocr_language`. In Parse, choose Local OCR → Tesseract and enter the names joined with `+`. The command checks installed packs before parsing and reports missing data without switching readers. Check `ocr_language` in the per-file JSON and `engines` for actual page counts. System packs can change, so a repeat with this reader processes the file again. Use a separate destination when comparing modes.

**Choose installed languages.** In the full command, try `librarian rip report.pdf --ocr missing --reader tesseract --ocr-language mar+eng` with Marathi and English data installed locally. Use exact names from `tesseract --list-langs`, in priority order, joined with `+` (up to 64 ASCII bytes). Tesseract defaults to English. Studio's terminal reader menu also lists local packs. The optional flag works on rereads, transcripts, checks of held readings and cleanup with a reread. Each Studio session checks a fresh local inventory and passes the exact selection to the reader. Missing packs and reported language loading failures stop the optical pass. Page receipts record the requested pack names when that reader ran. They cannot establish which dictionary contributed a word. A project cannot choose an executable on your behalf. Supply the reader and packs again for a later run. The restricted package does not run system Tesseract.

**Native amounts.** A damaged font can still contain legible numbers. Studio keeps numbers with attached asterisks or brackets and ASCII digits with attached currency codes or unit letters during a mapping read. It also keeps a partially lost number when the remaining text contains digits and only numeric separators, signs or reference marks. Check the original whenever the remaining symbols are ambiguous.

**Read attempts and retained text.** On import and transcript creation, `mapping_retained` lists the one-based pages where the local reader attempted to recover damaged font mappings and the result did not meet the coverage check. The import omits the list when empty. These attempts do not create a page reader entry or count as accepted pages in `local_ocr_pages`. The job can still report the reader it ran. A reread counts new conflicts separately and reserves all four OCR type styles when it needs to recover a damaged mapping.

**Recover damaged text in Studio.** The default `rip --ocr off` keeps the text layer. When you choose `--ocr missing` or `--ocr all`, a page without raster placements can also receive a local optical read if a failed font mapping affects at least eight words and two thirds of its visible words. The mapping must also fail on this page. Whole-page recovery protects numeric tokens, signs and existing glyph evidence. A failed font can produce plausible digits or mix them with capital letters and colons. On a page already selected for recovery, the replacement must be an actual OCR number of the same length in a unique matching position with at least 90% confidence. For two or more plain digits each character needs support from three different source strings on other lines. A mixed token, isolated digit or number with a thousands comma needs four such lines, clear space on both sides and an actual digit disagreement. A single digit needs at least 98% confidence. The comma must already appear in the OCR and match the measured marks. For a grouped figure the inspector also checks three other rows in the column and holds the figure if it sees a competing decimal. These rules cannot add a sign or turn an OCR period into a comma. The original word stays at the position given by `digit_source` on the OCR word. This can raise the final `mapping_displaced` count above the initial `mapping_words`. The table inspector checks the support again. A `digit_mapping` hold keeps the amount out of figures unless the table and its witnesses support a separate `optical_check`. Even then, it stays out of totals. No additional OCR pass is required. The reader must support at least four fifths of displaced source boxes. A reading must align to one original, and the union of confident reading intervals must cover at least 65% of that original’s width. An empty heading retry needs 80% width coverage. These geometry checks cannot verify spelling. In Blocks, the header reports displaced words and coverage gaps. Use `librarian studio inspect PROJECT --page N --words` to see `optical_recovery` after replacement. `coverage.missing` and `coverage.weak` identify original word positions in the page array, starting at zero. A null `coverage` means measurement was unavailable. No edit or publication decision follows from those lists. Otherwise the original reading stays in place. The map retains the original boxes even on successful recovery. After a raw import, `studio reread` in `missing` or `all` mode can perform the same recovery on an unedited page without placements or publication holds. Look for `mapping_words` in the page plan. In the child report, `mapping_displaced` counts native word positions kept underneath the new reading, `mapping_recovered` lists accepted pages and `mapping_retained` lists attempts that kept the original text. Focused line checks and full scans stay separate. Check the page against the PDF before quoting it. Use `--ocr scan` to explicitly ignore the embedded text on every page.

**Empty column headings.** During whole-page OCR for a damaged text mapping, Librarian may read up to four empty headings again. The table needs drawn cell borders and aligned records on painted rows. Each new word must fit damaged source text, and the words together must cover the original spans. The retry accepts letters and spaces only. It leaves occupied cells and body values alone. The raw words carry `reread`, the original boxes stay available, and the page still needs source review.

**Damaged table text.** On a page routed for additional processing, a native table or its headers can show substantial glyph loss. Records keeps the cells, words and column paths for review and adds `unreadable_table_encoding`. It withholds normalized figures, price claims and arithmetic checks for that table. A separate raised footnote cannot reopen a held amount. A damaged font can produce plausible digits by accident. Inspect the original or reread it optically before relying on a value.

**Raised notes beside short amounts.** When two longer amounts in the same column show the same measured superscript, the reader can restore a matching raised note beside a short integer. It checks the original baselines, fonts, column alignment and intervening rules. The cell keeps both printed tokens, and the separate record reader still checks ownership and signs before offering a figure.

**Quoted unit notes.** On positioned native PDF tables with a measured header, records can carry a separate `printed_unit` (for example, `[$ millions]`). It quotes a centered line between a table caption and the grid, with the page, both adjacent text IDs, box and word indices. The reader rechecks the complete line against positioned words and skips struck notes, differing baselines or competing lines in the gap. A note is a reference for inspection. It never rescales an amount, supplies a missing column label or assigns a unit to every row. A table drawing on a continuation unit source keeps that separate source alone.

**Printed rows under a ruled heading.** When a printer tiles the background, only the outer borders and complete row coverage count. Interior tile seams cannot set or veto a column boundary. A heading can mark columns even where their lines stop above the records. If contiguous backgrounds establish each row and amounts repeatedly line up under each column, the reader keeps the heading, row labels and values in one table. An empty heading with undecodable source words stays empty. A doubtful OCR fragment covering several value positions remains one observation across those positions. Two pieces of an OCR number split at a grouping comma may share a cell. The reader can close the space in a plain body cell only for consecutive OCR words on one line with matching type and no competing marks, links, fields or dividers. Both source positions remain available. A slightly overwide OCR box may stay in its column when it covers a single undecodable native box inside that cell and touches no other word. Its center must lie inside the native box. For a one- or two-digit value with unusually wide padding, the character counts must also agree. Both exceptions preserve the original words and supply no evidence for column alignment. Inspect such rows against the original page. The parser does not reconstruct missing amounts.

**Check numbers in Desk.** In **Inspect and edit blocks**, press `d`. Choose one flagged number or the current batch, then choose a local reader. Desk opens the comparison as soon as the reader finishes. Each row shows the saved reading, then the 200 and 400 dpi readings. Press Enter on a result to select its source block. If exactly one nonempty table cell owns that word, Desk shows the row and column and starts **Correct cell** there. Repeated values in other cells do not affect the selection. Esc returns to the list or requests a stop during reading. The check never applies corrections.

**Coverage after recovery.** Inspect and export report `recovery_pages` in addition to unread images. Review `missing` when original word boxes lack enough optical coverage, `weak` when coverage depends on low-confidence readings, and `unmeasured` when the overview could not evaluate a page. A single page can have different missing and weak positions. Page inspection has its own work limit and lists original word slots in `optical_recovery`. The export receipt records these groups under `coverage`. A match in position cannot establish spelling or sign.

**Review damaged PDF lettering.** Missing and All can use OCR to replace damaged native lettering in the new project. In Studio on Mac, inspect the proposed pages and word count before saving a reread or continuing to Clean with either mode. A completed Reread separates pages that used replacements from pages that kept the originals. The number of displaced words excludes whole-page scans. Compare replacements with the PDF before relying on the copy.

**Comparing the same ink.** Each local reading reports `aligned` and, for a single upright numeric observation, its `token_bbox` in page points. The crop follows the scanned ink even when OCR adjusted the baseline for layout. A neighboring standalone sign inside the margin can make the crop ambiguous. The comparison requires both readings to overlap the selected word. Review larger groups and accounting parentheses against the whole page.

**Selecting an amount.** On ordinary and scan-only PDF projects the desk shows the actual reader with the two crops. Returning to the block clears the previous search selection, even on the same page. Studio checks the source, project and revision again when you select a result. Saving an edit still requires a separate action. Both crops use one reader. Agreement alone cannot verify a value or its sign.

**Check numbers against the print.** Run `studio check-numbers PROJECT --page 3 --plan-only` to list up to 32 low-confidence OCR numbers and number-shaped native words from a font with substantial missing glyphs on the same page, in original word order. The list focuses on tokens that can survive a whole-page OCR pass. Other damaged strings containing digits remain available by explicit word position. The plan starts no reader. Omit `--plan-only` for the local comparison. Page numbers start at one. Word positions start at zero. Pass the returned `next_word` to `--from-word N` for the next batch. Alternatively, repeat `--word N` for up to 32 distinct OCR words containing digits, even at high confidence, or flagged native numbers. A successful OCR pass can leave earlier native digits in place. The check includes the original undecodable words in its assessment of the font and only offers live numbers. It also works on older projects without rewriting their saved findings. Use `--revision TOKEN` to bind the positions to a saved revision. Only visible, unedited blocks or cells qualify. After a cell correction, the other cells remain available. If a legacy edit has no cell history, the entire table stays out of the plan. Pages with a publication hold are unavailable.

The command compares each token with separate 200 and 400 dpi crops of the source PDF. With an explicit Tesseract reader, it can read up to four crops from one page together. Each resolution runs in a fresh process. The reader checks frame count, order and dimensions, including frames with no words. Uniform crops have no visible glyph and are skipped before OCR. A missing scale leaves the comparison unavailable. Select one number at a time if your Tesseract build lacks TIFF support. It checks a word, including any sign inside it. A sign or footnote in another position needs separate inspection. Use `--reader` to choose the local reader. The full command supports `--reader tesseract --ocr-language eng` with installed packs. Use `--progress` for JSON progress on standard error. The `librarian.number_check.v1` report omits text unless you request `--include-reading`. Treat that output as private. A plan accepts none of the reader, progress or text options.

Each check specifies its `origin`. Native checks report `null` for `confidence` because the PDF text layer gives no assurance that its character mapping is correct. `matches_ocr` and `matches_native` mean both readings match the respective saved token. `different` means the two readings agree with each other and differ from the saved text. `disagreement` means that the readings differ. A split or absent result is `inconclusive`. Review `crowded` and `unavailable` positions on the original page. The same reader can repeat an error. An aligned reading that starts with a digit and contains only ASCII digits, commas or periods gets `possible_missing_sign: true` if the target image shows a separate horizontal mark before taller ink near its vertical middle. The field is omitted otherwise. Desk shows **Check sign**. Even matching readings stay inconclusive if either view triggers this warning. Disagreeing readings still disagree. Touching, faint or clipped marks may go undetected, and an unrelated stroke can trigger a warning. Inspect the original before deciding. No sign is inferred or added. No status certifies an amount. The comparison uses no AI edition or OCR cache and makes no changes to the project.

**Suspect font mappings.** Some PDFs encode whole passages as ordinary Latin letters and punctuation that bear little relation to the print. The raw parser checks repeated punctuation inside words together with unusual vowel patterns in the same font. A second signal checks for long runs dominated by Latin-1 letters such as `Ü` with unusually many distinct accented capitals across words. Studio requires evidence on the individual page and in the document before attempting optical recovery. It never identifies broken text by font name or language alone. A substantial match sends the page to the `ocr` route. Studio records one `suspect_encoding` finding per affected page with the original word positions. The warning alone changes no words and starts no reader. Compare the print or use `parse --ocr` with the appropriate language installed. Reread text still requires review.

**Measured mathematical symbols.** Some Computer Modern and AMS fonts have ambiguous text mappings. For a single exposed glyph the reader checks the embedded subset inventory, all four [font coordinates](https://ctan.org/tex-archive/fonts/amsfonts/afm) and opaque dark ink. Explicit subset tags must agree. The reader checks the open side of a membership sign and the diagonal arms of an asterisk. Of the double-struck capitals, only ℝ has a shape check. It requires separate stems, a bowl and a leg. Other capitals keep their original text. A straight stem fails the membership check. A competing capital with the same measurements blocks substitution. A confirmed `math_sign` records the original scalar, character index, recovered value, geometry and embedded font digest. Use the Studio finding to check the source. The reader attempts at most eight inspections per page and 64 per document. Hidden, scripted, revision-marked and overlapping words keep their original readings.

**Party names in a caption.** Changing a court caption from a grid to paragraphs preserves the printed line breaks. Joining OCR fragments within one line still requires touching boxes, support for the whole word in the source and the same checks used inside a table cell. The original word slots, explicit marks, links and native font evidence stay available.

**Review overlapping ink.** In Studio, jump to a contrasting ink finding to inspect the original. A true `contrasting_ink` value means the reader found colored samples between dark strokes in the same columns. A false value means the box was sampled below threshold. An absent value means unmeasured. This applies separately to displaced OCR readings. Related cleanup choices require human review. This observation cannot establish a strikeout, a replacement or the intent of the writer. The reader checks bounded horizontal OCR boxes on available color frames. To inspect a hidden layer request `--ocr all` or scan the full page. OCR off skips this check. No result certifies an unmarked page.

**Reading order in narrow columns.** A page of native text can contain two or three independent lists with matching baselines. When a list jumps to the next column and back, the reader compares the PDF word order with the gutters, line spacing and changes of indentation in each column. Numbered passages and hanging references can continue down the page. Replacing a tentative table also requires references in every column and one alphabetical sequence of main entries across the page. Where repeated hanging indents distinguish entries, Studio keeps a separate box on each side of a column break. If a hanging continuation starts the next column after an open parenthesis or a comma, Reading can present both boxes as one item. The transcript keeps them separate. The check skips drawn grids and pages with model regions. Compare the last entry in each column with the start of the next one.

**Printed rows and list breaks.** A complete ruled grid can prevent an index from taking over the page. The one-use transcript accepts separators the writer adds between adjacent lists. A literal opening for an HTML comment inside a source block can still stop that export. Inspect a saved project and its original text in that case.

**Check the scale under horizontal bars.** An experimental chart review can cite a short, centered caption just below three or more numeric ticks on one scale. It needs a clear strip of space, a single eligible line and no competing legend or neighboring panel. The reader can look past a white rectangle only when it covers the panel, the ticks and the caption, and earlier objects have clear bounds outside it. A caption such as `Percent` keeps its printed word references. It never rescales the values. Check the caption and the endpoints on the page before using either.

**Recognize the caption gutter in an editable scan.** A third column containing only the same isolated closing mark in every row can separate names from a short identifier. The reader checks the printed line spacing, blanks and positions before replacing an unruled grid with two paragraphs. Overlapping form fields, redactions and ambiguous row assignments keep the grid intact. A successful conversion keeps every printed separator on its assigned row, including blank lines. The original marks and competing readings remain available for inspection. In a caption, closely spaced uppercase fragments from a hidden scan can be joined if the complete name appears between the same two words elsewhere on the page. A detached abbreviation stop can stay with its printed letters. Neither adjustment replaces a letter.

**Count visibility checks at the point of use.** A dense page can finish within the limit when its words are covered by early matches. The page allowance remains 16 million comparisons for word containment and 8 million for later form separation. A possible overlap still requires inspection. An exhausted check stops without returning a partial clearance.

**Survey charts.** A percentage chart can arrive as either a picture or a table. The reader checks the same printed scale, keys, row labels and bar measurements for both. In a picture it must also reproduce every word and bold span in display order. A value needs a printed number and a matching segment. An unlabeled remainder stays empty. The picture keeps its scale and each value belongs to one editable cell.

**Checking a printed strike.** A straight stroke or a side of a filled bar may contain intermediate points. A gap, a bend or a reversal disqualifies that simplification. For a pale bar crossing a single pale word the reader requires a unique matching centerline and checks the final page image for a continuous contrasting stripe. A measured endpoint inside the word leaves the rest of its spelling and punctuation outside the strike. This check never restores covered text or determines whether someone intended to accept a change.

**Read next to a banner.** When a banner touches a side panel, the rectangle around both can cover a paragraph between them. The reader checks for consecutive lines of body text in that gap before joining the drawings. This check keeps the paragraph in the reading order. It cannot recover covered words or resolve a blank preview. Compare that warning against the original in another viewer.

**Check the embedded font header.** The reader stops at the standalone eexec command in a supported Type 1 header. A missing or malformed boundary leaves the original character in place. The reader inspects declarations as data and never executes the font program.

**Renderer limits on Mac.** Studio can use two renderers for source checks and then two for illustrations when power, memory and temperature permit. Each phase still needs an eligible workload and a PDF up to 32 MiB. Critical memory pressure requests a stop during parallel publication. A failed parallel command or a memory stop keeps the window on one renderer until the next successful publication. Studio never retries publication automatically. Check the destination before trying again. The CLI defaults to one renderer per phase.

**Reading a verification result.** In `studio verify`, `print_summary` totals the source measurements across the pages reporting checks. A null value means the edition did not supply these counts. An empty report has zero pages. Without a project, the verifier checks the receipt for internal consistency. With a matching project it compares every reported page against the source map. A successful comparison can still report unmeasured readings. Neither step performs OCR.

**A change in the level of a list.** In a table with amounts beside the final line of a description, a new entry can start one indent farther left. The reader can move the start of that description to its own row when two earlier boundaries show the same hanging indent and the new lines confirm the change at the end of a group before a blank-label amount or at the edge of the grid. The amounts stay in place. Check where each group ends and whether a separate heading belongs above it.

**Long descriptions between a key and a mark.** Two adjacent entries can both have a short key, a description and the same single mark in another column. If the keys line up with the starts of the entries, the marks have a consistent position and a clear line gap separates the paragraphs, the reader can return a misplaced continuation to the first entry. It leaves the keys and marks in their own rows. Compare the text and the marks with the source before using the table.

**Unpriced names in a schedule.** A short name can occupy a line of its own above two indented descriptions. When their final lines share the same numeric columns, the reader can return the wrapped lines to their entries and keep the name on its own row. The reader leaves the amounts in place. If the heading and part of the first description share a cell, look for a separate bold line, hanging indent, two aligned figures and a return to the left margin in the next row. A short line needs a matching wrap in the following record. A later change of indent may start a new entry. When the next series has a printed heading of its own, check that it stands on a separate line and has no amounts. Check the association between the heading and each entry against the page.

**Closely spaced scan lines.** A short line can overlap the rectangle of a taller line. Before treating it as raised or lowered text, the reader checks for two distinct pairs of OCR words that sit one above the other with no overlap in the printed ink boxes. It keeps those lines separate when both pairs agree on the original lines and direction. A single raised mark stays eligible for its usual placement. Spelling and source positions remain unchanged.

**Switching Paddle OCR readers.** Studio can reuse a saved reading only with the same reader configuration. The reader ID includes the runtime, detector weights and settings, the base recognizer and dictionary, and every available optional model and dictionary. Changing these files triggers a new reading. Earlier Paddle entries stay on disk. Run `studio doctor` and inspect `ocr.paddle.files.detector_config` and `ocr.paddle.optional_readers` (`ready` and `invalid`). Restricted Studio refuses an incomplete staged reader. Wait for active jobs to finish before replacing an installation.

**Choose the offline readers.** Both `tools/package_studio.py` and `tools/package_workbench.py` accept `--paddle-engines PATH` for base Paddle OCR. Point it at the prepared `engines` directory. To include extra readers, add `--paddle-reader NAME` once per reader. Choices are `quick`, `cyrillic`, `arabic`, `devanagari`, `korean`, `thai`, `tamil`, `telugu` and `greek`. For example, `--paddle-reader quick --paddle-reader thai` adds `rec-quick` and `rec-thai`. Each folder includes `inference.onnx`, `inference.yml` and `manifest.json`. The packager checks each requested pair against the release pins. Restricted Studio compares the optional readers on disk with the list in build.json. Missing or unexpected pairs stop Paddle OCR. Verify the inventory against its separately recorded SHA-256 before running the transferred kit. Extra readers can change a transcription. Check `paddle` in `build.json` and `ocr.paddle.optional_readers` in `studio doctor` against the installation used for qualification. The 512 MiB limit covers the whole runtime.

**Check possible digit misreads.** Even a confident reader can mistake a digit for a letter. Check for I, l, O or o beside digits, even in a two-character date or reference. A final lowercase i after two or more digits also merits review. An isolated I, l, O or o can appear immediately after a currency or tolerance sign or before a percent or per mille sign. Separate tokens must touch or be close on the same printed line. If any such tokens occur, Parse includes `numeric_word_checks` in its JSON summary. The keys are one-based page numbers and the values are zero-based word positions. With `--words`, use those positions in the saved page to locate the print. Studio links the finding to the source and avoids repeating a low-confidence notice. When you reopen an older project, findings include newly recognized lookalikes in readable source words of visible blocks. A finding on an embedded scan layer points to the original page. The number reader still requires eligible visible words in unedited content. This leaves the saved capture and edit history intact. The reader leaves the characters untouched. Identifiers and units can legitimately mix letters and digits. Other errors, including substitutions between two digits, can escape this check.

**See which words were inspected.** The parse summary and the coverage section of an edition receipt include `print_checks` by source page. `math_signs` counts recovered symbols. For OCR and hidden text, `ink_measured` and `ink_unmeasured` distinguish a pixel check from a skipped position. `contrasting_ink` counts measurements that need a closer look. Competing readings of the same area can each have a measurement. These counts describe the source, even after a later edit. A missing report on an older reading means the counts are unknown. With a project, edition verification compares the recorded counts with the saved source map.

**Statistical headings on scans.** A row of paired columns can carry two distinct levels above its column labels. Librarian checks the physical gap, repeated sample sizes or repeated measures, centered labels, the two subcolumns in each group and a printed line below them. The words keep their source IDs. Counts and percentages are transcribed as read, without inferring a total.

**Column totals in adjacent plots.** A figure may compare counts on one axis with percentages on another. Each panel keeps its own printed title, unit and category labels. Studio makes a linked table only when the printed numbers agree with the individual scales and the complete column outlines or fills. The figure keeps the ticks and the legend. A second row of words needs its own legend symbols. Unexplained marks across figures or labels can keep the entire panel as a picture. Studio never supplies a value for an unlabelled segment. A linked chart can also retain its vertical axis titles alongside the printed tick labels. The reader checks the text direction, position and grid before moving any rotated type. Separate groups along an axis and strokes crossing the title can prevent a match. Ambiguous titles stay in the page data.

**Reading a survey chart.** A qualifying chart places its labelled values before the percentage scale printed beneath it. The table points to the picture ID that holds the ticks. Any readable word belonging to another block inside the region prevents this conversion, including a retained OCR layer. An existing continuation between pages stays intact. An inferred cell can contain two adjacent numbers. Librarian separates them only when the horizontal percentage scale and left axis match the bars, each number sits in its own matching segment and the row keeps its printed word order. A ruled table, an extra line inside the grid or an ambiguous grouping keeps its original reading. A blank cell carries no estimate of the missing percentage.

**Emphasis in a chart.** When two panels share labels, the reader follows bold title words into their own cells, even when spacing changes. A style that starts midway through a word or extends into unrelated values prevents this conversion. Keep the source figure for styles the cells cannot express.

**Source checks without an edition.** The review plan includes a `source_checks` flag for every question. The Held view (h) includes unmarked questions where both readings require inspection, even without an attached edition or outside its page range. Only an actual saved assessment supplies a vote. Held readings require individual selection. Applying a correction closes review of the earlier edition. The confirmation counts saved source checks you marked Later, even though they appear in a separate filter. It excludes Keep and questions the edition did not assess.

**Redo after bookmarking.** If you undo a correction and then mark that reading Keep or Later, Redo asks you to clear the bookmark before restoring the correction. This applies to exact question replacements in the journal, including batches. Unrelated bookmarks stay in place. Legacy edits without recorded ranges have no question match.

**Attaching an edition.** Interactive review checks the proposal against the recorded decisions, selection ranges and original block text. When the bookmark revision still matches, each covered Keep or Later decision must agree with the project. A genuine earlier edition remains readable when the marks change. Use `studio verify` for the complete asset inventory and an independent receipt pin.

**Keeping checked readings on the Mac.** Checking a reading stages it for the current review. Refresh asks before reloading and retains unmarked choices only when the source, revision, plan and readings still match. Reopening or closing a project, changing its text and quitting can clear the selection. Choose Stay here to return to the review. Only Accept applies the readings. Saved marks and inspection records stay separate.

**Mac completion details.** Clean with AI shows how many comparisons went directly to a person. Export lists the first affected PDF pages if a replacement character (U+FFFD) remains in the selected edition. If publication finishes while Studio is stopping for memory pressure, the next cleanup or export uses one renderer.

**Unique review fields.** Studio rejects duplicate keys anywhere in a saved review, including a repeated score written with a Unicode escape. The same check runs when you open, publish or verify an edition. Reviews may contain up to four million JSON values within the 128 MiB limit. If a review is ambiguous, use an intact publication or run cleanup again.

**Skipped comparisons.** A question recorded as requiring a source check before any comparison cannot also carry votes, scores, cache results or a human decision. Studio checks this even when you verify the saved edition without opening its project. A receipt pin still matters because it identifies the publication you received.

**Checking published bookmarks.** When the bookmark file still matches the recorded revision, project verification checks each saved Keep, Later or unmarked choice against its original question. A page selection covers only that page. A later bookmark change reports a stale selection and preserves the earlier proposal. An edition that records no bookmark file cannot claim a human mark. Keep an independent receipt digest for checking publication identity.

**Checking ink findings.** A page with a recorded contrast finding must list every positive word exactly once, including displaced OCR readings. A missing word fails verification even if the shorter list and count agree. If a measurement is missing or disagrees, inspect the original before continuing. Older projects can lack measurements. A positive word still requires review even without a summary finding.

**Locating the sampled print.** For a page with `scan_frame`, use its pixel dimensions and deskew angle to revisit the image used to judge OCR type. A word's optional `scan_top` gives its vertical position before line alignment. Use this in place of `bbox.y` for optical inspection. Keep the ordinary box for text layout and editing. Older files without the frame cannot establish the precise sampling position.

**Checking a stroke on the finished page.** For pale strikes and multi-segment strokes simplified to a line or bar, the reader checks a small area twice. It compares the normal view with the same view while the candidate path is temporarily hidden in memory. Both ends and all eight sections must show the effect of the path. Only an active path may be isolated. A pale strike ending inside the final punctuation requires a measured letter boundary. Unsupported candidates stay in the page geometry. This check cannot determine editorial intent.

**Detect the language on a scan.** On macOS, choose **Detect language** in the Apple Vision reader list or use `--reader vision-detect` with an OCR operation. For example, `librarian rip scan.pdf --ocr missing --reader vision-detect --output scan.librarian` asks Vision to select a language model for each image. Recognition and language correction run locally. Results depend on the scripts supported by the installed system. Check mixed languages and handwriting against the original. The JSON reader name is `vision_detect`. Its saved observations are separate from the English readers. Repeated reads can reuse the same plain OCR font slot across readers. The reader identity belongs to the observation, independently of font styling. Ordinary import still leaves OCR off. `vision` and `vision-fast` keep their English settings.

**Column breaks.** At a continued paragraph or list item, the reading copy uses the original letters to decide spacing. For example, a Chinese word split between columns stays together even when emphasis ends at the break. Transcript retains the block break.

**Form labels.** In a complete native form with distinct labels ending in a colon, Studio can mark each label as a header and keep its value in the body. An optional sparse column may contain captions. Compare the labels and values with the PDF before relying on the table.

**Marks in code and continuations.** Marked code uses `<pre><code>` with escaped source text so that strikes, underlines and highlights can coexist with literal punctuation and indentation. Ordinary code stays fenced. When the transcript restores a line-end hyphen beyond a measured strike, the hyphen remains live. The source word, line break evidence and saved edit history stay intact.

**Printed citations.** Layout Markdown keeps simple bracketed citations readable in closed blocks when the entire document parses identically with and without the escapes in both supported Markdown dialects. Tables, links and ambiguous pairs keep their protection. A reference resembling a link definition stays visible. A literal exclamation point before a generated link cannot turn that annotation into an image. Original annotation targets remain available in the layout.

**Form answers and printed labels.** Layout Markdown keeps contrasting squares, circles, checks and unknown glyphs inside list items. A flat run of consecutive decimal labels such as `22. ` and `23. ` can start a Markdown ordered list at the printed number. A gap, restart or nested item keeps the run literal. A styled label or a printed number such as `007)` remains inside the item. An explicit page comment closes the previous list before indentation starts again. These changes leave the source letters, page slots and list levels available in JSON.

**Measured strikes.** Some PDFs place one en dash over each letter. The reader checks every dash against the letter beneath it and uses glyph advances to recover visible spaces. For a measured strike ending inside an underlined word, only the covered prefix carries the strike in the text spans. The original word and its box remain in the input. The optional `marks.strike_shape` records the source byte boundary or the overprint and its spacing. The raw layout retains overprinted dashes. Studio removes them from a marked reading only when all affected byte ranges can be mapped. Review holds still apply.

**Printed table headings.** The reader checks where the printed dividers start and stop. A section label can span a closed band. A range can span smaller fields when both printed endpoints and the surrounding rows agree. A gap before a unit can stay inside a centered value. Inspect the PDF before using the inferred cells. The original word positions remain available.

**Merged table export.** Default Markdown preserves grouped headings as HTML. In styled reading Markdown, each projected heading keeps the measured emphasis, link labels and raised references of the cells in its path. Plain text still omits inline styling. Large tables in page order are written in one traversal. An out-of-order table retains the source order within each row. Both paths keep the original cell addresses, including the repeated headings of joined pages.

**Saving results in the terminal.** If the last step cannot save `parse-history.json`, choose **View results** to inspect the completed run, or **Retry saving history** to add it without parsing again. Keep the results folder even if history cannot be saved.

**Saving results in Studio.** When writing Layout history fails, the most recent unsaved entry stays in its workspace. Open the temporary entry to inspect the files and choose **Retry saving history** after addressing the error. The retry writes the history entry without running the parser. Keep the output folder. Closing the workspace or another failed history save replaces the temporary view.

**Saved parses.** A folder parse includes the reader revision in its settings. Changing that revision prevents reuse of an earlier result. Use a separate output directory to keep both readings. A saved Studio project retains its original addresses and editing history. Import a fresh project for a new reading.

**Reader memory.** `librarian parse folder -o results --jobs 1 --worker-memory-mib 768` lowers the automatic threshold for each reader to at most 768 MiB, including on retry. This sampled threshold can miss brief peaks and excludes other processes such as a separate vision server. With this option the supervisor aims to check every 250 ms using native resident bytes on macOS, anonymous RSS on Linux or PagefileUsage on Windows. It checks that each reader can be measured before assigning work. If two consecutive checks on a running job fail, the supervisor stops the batch and reports the missing measurements. It stops a reader above the threshold, finishes ordinary jobs and retries the affected file alone in a fresh process with one inference thread and one reading lane. A further failure with OCR or structure enabled can produce a limited reading without those models. Inspect the file’s `attempts` and `note` in the JSON report. Rerun with more room to complete a limited reading. A low threshold can also prevent the limited reading from finishing. A limited retry or incomplete OCR pass preserves a complete Markdown and layout pair when its saved digests still match the ledger for that source path and destination, even with `--replace`. If the PDF has changed, the files still describe the earlier revision. Choose a different output folder to keep an incomplete reading separately. Reusing a result requires identical source bytes, matching settings and program version, and a compatible reader. If the reader cannot inspect or read a previous file during verification, it stops that file’s retry before staging any replacement. A missing file or a confirmed digest mismatch still requires a new reading.

**Reader reuse.** The parser checks for finished pages before it starts another page reader. When no crop is requested, the legacy PDF pass can record image regions without sending an unrendered page to OCR. An unsuccessful requested render still appears in the unread page list.

**Parallel files.** Use `--jobs` to set the maximum number of concurrent files. The coordinator can lower it to fit the estimated free memory and a shared vision server. Without a memory estimate it starts one worker with one page reader. A worker can reuse local models across pages. After reading a PDF, the coordinator closes that worker, including on a failed read. A rendered PDF can affect substitute fonts in later documents in the same process. A new process isolates the next PDF and adds startup time to an uncached batch. A verified cache hit can keep the worker available. As files finish, the remaining workers and any ordinary replacements receive the same revised allowance. The estimates help schedule work. They cannot guarantee that a large page will fit.

**Reduced reads.** When a sampled memory or progress limit forces a reduced read, the saved layout summary and the command report include that limit. Review `degradation`, `unavailable_source_pages` and `unread_pages` before using the result. Retry the same output folder with enough memory and the required engines. A completed, unchanged output pair takes precedence over a partial retry.

**Linux limits.** When sizing a batch, Librarian checks the memory limits of the process and its visible parent groups. It considers the throttle and hard limits on cgroup v2 and any combined memory and swap limit on v1. It can count clean inactive file pages toward the estimate. Hidden host limits and other processes can still reduce the available memory after startup.

**Incomplete readings.** The full terminal command `librarian --json parse folder -o results --ocr` reports a `status` for each file. `parsed` means the parser knows of no skipped work. A file can still require review. `failed` means it could not publish the requested result. `degraded` keeps a partial reading and returns exit code 1. Read `degradation`, `unavailable_source_pages`, `unread_pages` and `note` before using it.

`unavailable_source_pages` lists missing source content by one-based page number, even when OCR is off. It is omitted if all pages were available. A failed image directory can also hide later pages, so check the source before relying on the page count. A placeholder keeps later frame numbers stable. It cannot establish that a page was blank. `source_incomplete` reports this loss when no reader or retry limitation takes precedence. `unread_pages` continues to list skipped OCR separately. A page can appear in both lists.

`ocr_unavailable` means the local engine was missing and pages needed OCR. `ocr_incomplete` reports pages that could not be opened or drawn for OCR. `reduced_inspection` means drawing stopped and the retry omitted the search for additional image text. `reduced_retry` means the reader stopped and retried without OCR or structure models. The OCR page list identifies known omissions, starting at 1. A page can still have selectable text. The list can be empty for a limited retry. Pages intentionally skipped with `--ocr=selective` need no missing-reader warning. Rerun with the same options and leave saved files intact to upgrade a limited reading. If the engine set changed, use a fresh folder.

**PDF library jobs.** Before processing a retained PDF, the worker checks each page for redaction annotations. This includes resumed jobs and previously extracted documents. A redaction annotation, a page or annotation that cannot be opened, or more than 16,384 annotation slots on a page stops the job before it passes page material to an editor or model. Use a private Studio project for inspection. Painted rectangles and other ways of hiding content can escape this check. The check does not examine previously written output or a PDF rendered from an Office input.

**PDF bookmark depth.** Native PDF parsing follows the author's hierarchy, including groups without a local page target. An entry requires a nonempty title and a resolved local page. `parse --words` includes the outline in layout JSON. The reader visits up to 5,000 bookmark nodes. Outline depths above 255 are stored as 255. Markdown headings use levels 1 through 6. A fresh native import uses the revised hierarchy. Existing Studio projects keep their original map.

**Adjacent PDF headings.** In native text, two or more lines set as a single display paragraph can carry separate consecutive bookmarks. The reader can separate them before joining text when each line has a unique matching bookmark on that page, the titles match in order and the destination spacing agrees with the printed lines. It keeps the words, page and source coordinates. A partial sequence does not trigger this split. Image readings and pages with layout model regions keep their own grouping. The section list comes from visible headings, so some bookmarks can still be absent.

**Chapter openings.** Studio keeps two headings separate when each already has its own matched bookmark, even if their spacing resembles one multi-line title. This preserves both heading levels in new projections. An existing project keeps its saved blocks.

**Indexes with leaders.** Studio checks for an Index title on the current or facing page, paired Page labels or an opening letter, a clear gutter and two columns of aligned references. It reads each column down before crossing to the next one. A letter above a lone heading helps identify its indented children. The reader fits the text lines before attaching stray leader marks and uses the aligned page numbers to separate adjacent subjects. An isolated mark beyond a page number stays in the same line without changing its boundary. The reader preserves the printed slots and does not correct damaged digits. A detached printer’s imprint stays after both columns. Check misread digits, wrapped subentries and the occasional missed divider against the scan. The original rows stay in the project.

**Text beneath a painted label.** Removing one PDF text object in memory can leave the visible page unchanged. Studio checks bounded windows where one or more later filled paths enclose an earlier visible text object. A fully transparent fill with no stroke contributes neither a cover nor a table rule. The reader applies this check both when inspecting text objects and when collecting page geometry for import and export. A stroke can have its own opacity. Stroked paths and paths with unknown opacity remain subject to inspection. When a single closed four-sided clip puts the paint entirely outside the text and its inspection margin, Studio skips that comparison. Touching or uncertain bounds still get checked. It compares pixels with and without each object and requires evidence that removing the enclosing fills reveals ink from that text. White lettering can disappear against white paper even after removing a cover. If the first comparison is inconclusive, Studio repeats it on a black background within the original page budget. This second comparison can only confirm a hold. A visible or uncertain result on black still stops the import. If confirmed, Studio keeps the original evidence in the private project. The page’s `covered_text` binds each affected PDF object to its original word slots, including words that span objects. Studio marks those words as covered and requires review even when a later caption interrupts a solid fill. Direct parsing and the PDF job preflight stop on a confirmed run. An incomplete direct-object check can also stop import. Reimport older projects if their source slots cannot be checked. An unfinished PDF extraction requires the same layout, configuration and reader on resume. After extraction is complete, installing or removing an OCR engine does not change the saved reader identity. The source check still runs. The check covers direct page objects. A partial overlap, a nested form, bitmap, invisible text layer or complex clipping can still hide information. These checks cannot certify redaction.

**Inspecting retained PDFs.** The library checks the retained digest on the open file used for PDF inspection and rechecks the file and path before reusing extraction work. A changed source stops the job. A narrow filled path can still cover a full text object. The reader now considers positive-width and positive-height fills even below one point. Page rendering and short comparison windows have limits. Inspect the original for partial covers, complex artwork, hidden text and changes to forms. Studio checks for a stop request again just before publishing an import or a reread.

**Inspect dark marks.** Run `studio dark-regions PROJECT --page 5 --page 8` to review 1–32 distinct PDF pages, in order, without OCR. The JSON reports dark horizontal bands, uniform gray panels and explicit redaction annotations separately, including hidden annotations. The reader requires a confirmed page rotation and bounding box for geometry. Compare each rectangle with the retained PDF. Coordinates are top-left display points. Intersections refer to zero-based original word slots, including excluded slots. A partial intersection describes geometry only. The report contains no word strings or annotation contents. Keep it private. Status `possible_marks` or `incomplete` exits 2. Status `no_candidates` exits 0 and covers only the selected pages. The reader can miss slanted, thin, interrupted or light marks, and flag lines, headings or images. Scans may lack any underlying word slots. This command never removes text, clears a hold or certifies a redaction. Store and review the project on a trusted local volume without concurrent writers. On Windows the inspection opens the retained PDF with read sharing only. The annotation check covers every readable subtype and requires usable bounds for each redaction, including hidden ones. An unknown subtype, unreadable slot or missing redaction bounds makes the result incomplete. A known non-redaction popup outside the page can still leave a general form inspection incomplete.

**Damaged margins.** If the original text layer and local OCR repeatedly disagree about the first letter at the same edge, Clean keeps the affected starts for manual review. The check can look past interruptions from a neighboring column. It cannot authorize a correction.

**Index letters.** In the terminal choose **Reread locally → Dividers**. Use `studio reread book.librarian --mode dividers --plan-only` to see candidate gaps before the first entry for each missing letter. `--pages` limits the pages to render. Replace `--plan-only` with `--output letters.librarian` to make a copy. The mode skips protected and sensitive pages, runs without a cache and rejects `--fresh`. It requires a recognized index with at least two different uppercase Latin letter headings on consecutive eligible index pages or a single eligible page. Only entries with optical text qualify. The normalized mark needs one connected component carrying at least seven eighths of dark pixels. An upright single letter must match the source initial, ignoring case, and score at least 0.5. This is a filter. Engine scores are not calibrated probabilities. Studio adds the uppercase form in the copy. Existing row IDs and words stay in place. Compare the result to print. `reread.json` records `divider_readings` with the source slot, ink box where available, optical tokens, confidence, outcome and any new slot. Disagreements stay out of the text. Page `index_letters` in `blocks.json` preserves each inserted slot, following entry slot, original letter, reader and any reader ID alongside the word’s position and confidence. Further rereads retain this evidence while those word slots exist. A full-page rescan replaces them. Automatic tries fast Apple Vision first on macOS. `--reader tesseract` uses single-character recognition in the full CLI with local English data. `studio clean --reread` does not accept this mode.

**Navigate sections.** `studio sections PROJECT [--offset N] [--limit N]` lists visible headings in this revision in reading order. Skip zero or more entries. The default page size is 50 and the maximum is 200. `studio sections PROJECT --at BLOCK_ID` returns the enclosing path for one visible block, outermost first. A block before the first heading can have an empty path. Hidden, removed and unknown IDs fail. Each item includes the heading and last visible block IDs, inclusive PDF pages, heading level, parent ID and layer. Contents and index entries have their own hierarchy. Levels follow Markdown, from 1 through 6. The list reflects heading edits, undo and redo. It leaves the source map unchanged.

**Printed numbers in lower margins.** An isolated native number can move up or down as the page design changes. The reader checks centered numbers against uninterrupted physical and printed sequences. For a shift lasting one to three pages it requires two established numbers on each side. Each pair must agree in height. For a shift of two or three pages, at least two adjacent numbers inside the shift must also agree in height. An attached number separated from prose cannot establish the surrounding sequence. A short, aligned field label above a number can block this recovery. Retain margins to see the printed numbers in Markdown.

**Single pages.** Librarian keeps a title, address or form heading that ends with a number. To set aside a labelled line at the top of a single page, it looks for a printed page marker or a vertical separator before the number. Isolated page numbers and repeated margins in a longer document have separate checks.

**Line numbers in the margin.** A gap in a transcript can interrupt the printed sequence. Before joining the two parts, Librarian checks the surrounding text and table lines again. Each accepted number keeps one link to its original word on the page. Short replies and names can look like table rows. On fixed-pitch sheets with confirmed line numbers, repeated inset speaker names help separate turns. A number can also be stored beside each spoken line. When a font lacks a fixed-pitch flag, the reader checks line identities and measured character widths. A long answer can continue across consecutive sheets on the same grid. Two complete speaker labels inside a suspected borderless table help distinguish a short exchange from table cells. The reader checks printed caption dividers and can return a detached word to a contents entry when both columns match the numbered rows. A centered heading can span several printed rows and still occupy one Markdown heading. Paragraphs starting with a year and period or literal dash keep that punctuation in Markdown readers. A short, aligned US address ending with a complete parenthesized telephone number keeps its printed line breaks in one paragraph. Printed form fields, tag examples and operators stay visible when a Markdown reader interprets the document. Code spans choose a longer delimiter when the printed code contains backticks. Studio escapes printed table cells once, before it adds inline styles and local image links. A bracket column with a docket beside each group can keep related cases together. An unnumbered cover can use the same structure when every word in each printed row matches the following caption. Each page keeps its own words. The text retains the printed line breaks. On short pages between a caption and the opening speakers, hanging indents can separate participants and contents entries. A page number outside the column does not extend the sequence. A lower first page number needs three matching numbers in the next three headers. A full telephone number with a parenthesized area code stays in the text. The Markdown export escapes printed separators, including a single dash or a short interruption at the end of a turn. This keeps a reader from treating them as a heading underline. On an unruled page with a separate column of native numbers, the reader can also use two nearby pages that independently confirm the spacing and sequence.

**Reading index margins.** On a two-column index with aligned locators, the reader keeps short instructions above the page labels unless a marginal folio and optional centered title support a running header. Only an isolated label next to the opening initial is set aside there. An ambiguous digit in the gutter can make the reader decline this layout. Small outlying marks keep their source slots. A heading, label or page reference still needs a source check before use.

**Small print below an index.** A slanted line can leave short digits on a separate baseline. Studio checks adjacent word boxes before combining a detached imprint. If the boxes overlap horizontally or sit on separate lines, it keeps the original rows in vertical order.

**Index entries and headings.** In the section navigator, a later index entry alone cannot promote a single lowercase token in ordinary native body text to a heading. This keeps short words between examples and named command results under their actual section. Earlier contents, distinct typography, numbered sections, scans and author bookmarks retain their own evidence.

**Find headings.** `studio sections PROJECT --query "menu commands"` filters the current heading titles before pagination. Matching lowercases the text and collapses whitespace. The phrase must contain a nonspace character. The session `sections` action accepts the same optional `query`. Do not combine it with `at`. The one-based `ordinal` of a heading refers to the unfiltered list for this revision. It stays the same in a filtered list and in an enclosing path. A new revision can change it. Use the block ID and revision to jump.

**Printed digits in the terminal.** Read block shows measured superscript and subscript digits in text, individual cells and a matching table overview. When the two marks conflict the original digit stays visible. Search, editing and saved text use the original characters. Editing a cell shows its plain digits, including footnotes.

**Edits near raised notes.** The Mac editor warns when an exact selection cuts through a raised or lowered span in the saved reading. Retyped letters lose the original marks even if the digits look the same. Use Undo to recover them. For a measured raised suffix within a native table word, the Markdown exports can preserve that suffix after edits elsewhere in the cell. The original letters must survive the recorded edits and form a separate word in the final reading. After a save, Undo or Redo, the Mac app uses the matching project snapshot to update the export warning. If that check is unavailable, export stops on an uncertain reference. This check also requires the original grid, a matching style range and a source word without a link. A replacement of that word, missing ranges or an uncertain match prevents the export from attaching the note to edited text. Always check the saved reading against the original page and both exports.

**Saved reading in the Mac inspector.** For a block or selected cell with measured superscripts or subscripts, the inspector shows the saved reading above the plain editor. The reading stays at the saved revision while you type. The read-only overview can raise or lower digits when the cell text and separators match it exactly. Select a cell to check the position of a reference. If the inspector cannot show the range, check the original page. The block list and the approximate page preview can show decimal digits raised or lowered. None of these displays change the stored text or the position used to select it.

**Section navigator.** In the Mac app, ⌘J opens Sections. Type part of a heading, press Return or ↓ to focus a result, then press Return to jump to its block. The page number is the PDF page. The path above the list follows the selection or the first visible block on the page. Choose a parent to jump up. Edited titles carry a green dot. The path and results use saved changes in this revision. Find (⌘F) also searches body text.

**Extraction findings.** Choose **Inspect findings** in the project or press `f` in **Inspect and edit blocks**. Choose a reason and a location with the arrow keys or Tab and Shift+Tab. Press Enter or Space to open the location. The first list counts findings. Each location shows the underlying count for that check. A visible target opens at its block ID. A location tied to a single word in one visible block shows its zero-based source page word number. For a disputed reading this is the linked word. In a table, the editor focuses the current cell when exactly one cell owns the word and that cell contains text. To see individual readings in the selected block, press **w**. This shows the captured words before edits, their original page positions in points and any linked alternatives. Choose one to locate it. Shared or missing destinations stay at page level. A choice does not change or accept a reading. **Page only** opens the page with no block selected. An OCR conflict in an evidence block can lead to several locations. Each disputed word counts once. Only a unique visible owner of its linked source word is a block target. Press `p` in Blocks to save a page PNG. Esc from the location list returns to reasons. Opening a finding leaves the revision and review marks unchanged.

In **Inspect and edit blocks**, press `s` to open the list. Use the arrow keys or Tab and Shift+Tab, then Enter or Space to go to that block. Esc returns to the current selection. The session accepts the `sections` action with optional `offset` and `limit`, or `at`, inside the revision request. Use `studio section-schema` or the session action `section_schema` for the entry schema.

A whole-page OCR retry for damaged PDF text works on a private copy of the page. If the retry falls short, it leaves the existing words, conflict links and rules intact. A skipped duplicate cannot serve as a replacement word. Fresh parses use a new checkpoint revision.

On modelled tables, Librarian checks whether the proposed cell edges clip assigned words. A shared divider can move into the gap between words on opposite sides. A spanning cell constrains only its exterior edges. Conflicting word extents or a detached word leave the affected divider in place. This adjustment leaves drawn grids, table text, word assignments, spans and header roles unchanged. Use the linked words to inspect a cell whose boundary remains uncertain.

Studio preserves the printed hyphen in Transcript when a list item ends partway through a word at a column break. Reading can join the item to its single unedited continuation on the same page. The joined range links to both blocks. Filtering out the continuation leaves the printed mark visible.

**Time a new import.** Run `librarian --json rip INPUT.pdf --output NEW.librarian` and inspect `stages_ms`. Its consecutive wall times add to `elapsed_ms`. They cover setup, copying and hashing the snapshot, parsing (including any requested OCR and progress callbacks), projecting the editable blocks, validating the map, initializing the files and schemas, checking and composing the transcript, then publishing with the final disk syncs. `parser` gives detail within the parse stage. Count it once. Each completed import has its own clock. Process launch, queue time and printing the report fall outside it. A zero can mean less than one millisecond. Timings stay out of project bytes and revision IDs.

For an automatically selected picture with one visible caption, an illustrated Reading export examines the paper at full resolution. It protects the original label boxes. To exclude tips of linked caption letters at the bottom edge, it checks for continuing strokes in the verified page below. The check adds no pixels to the published image. Moved captions keep their original word coordinates. The receipt names the margin method `linked-paper-v2` and records any cut in `source_crops`. The method can change margins when an old project is exported again. Keep any previously issued edition and its receipt. Transcript, manually set crops and supplied replacement files keep their original bounds.

Fresh Studio imports separate a distant glyph from an upright word when the vertical gap exceeds the incoming character size, with a one-point minimum. This keeps a chart label above its axis tick in a separate word box. Existing projects retain their saved words and review locations.

Tesseract must support TSV word coordinates. Librarian requests this output directly. A local `TESSDATA_PREFIX` can point to a folder of trained data without a separate `configs/tsv` file. The Tesseract reader reports an error if the coordinate header is absent. The optional multilingual pass keeps its first reading if the specialist cannot return word boxes. Re-run older parse folders once to refresh results made before this check.

Local likelihood cleanup checks the model and scorer before consulting saved decisions, even when every comparison has already been cached. Choose regular files for both. A symbolic link as the final path component is rejected. A changed input during comparison stops publication.

Local likelihood scores are saved under the project lock after the scorer exits cleanly and the project revision is checked. A validated fresh skip retires its matching saved result. With caching enabled, once a live likelihood comparison finishes, Ctrl+C in the CLI or Esc in Desk gives the local scorer up to five seconds to close and validate progress. A timeout leaves the last checkpoint unconfirmed. Desk checks the stop request again before publishing and shows the destination if the edition was already saved. Use the default cache mode to reuse completed decisions. If a refresh fails or times out, older entries can remain. Retry with `--fresh` to recompute them.

`studio check-held PROJECT --edition EDITION --manual-only` checks unmarked manual questions within that edition. Its `librarian.manual_optical.v1` report uses the original question numbers and the same controls as the default report for held readings. Multiword changes, ambiguous boxes and protected pages cannot confirm a reading. The check treats a scan as ambiguous when it covers more than a quarter of another word’s width and at least half the shorter box’s height. A difference with `matches_alternative` supports only the indicated occurrence. The check leaves every question unchanged. Numbers still require a human decision.

On an unmarked OCR question where a numeric token differs by a digit one and a lowercase L, press `b` to save a private `.html` comparison. For the CLI, use `studio compare-print PROJECT --question N --plan-id ID --mark-revision MARKS --output PATH.html`. Read the one-based question number and both IDs from `studio plan PROJECT`. Pass the same optional `--edition EDITION` to both commands. Choose an unused file outside the project. It contains original page excerpts, including nearby words. The two groups use positions from the PDF's hidden text, including words outside reread areas. The labels may be wrong. The disputed word and examples share a scale. Check the surrounding print in the separate overview. The file records a snapshot and cannot change a question or mark. JSON reports the page, revision, word slots and crop targets. A protected page, a missing pair or examples on only one side give no comparison.

In the terminal proof sheet, press `v` on a question to see the original print above the current and proposed readings. Press `c` to see more of the line, including nearby punctuation or a detached page number. The bar above the image marks the width of the original words. Press `c` again for the close view. Switching views resets zoom. Use `+` and `-` to zoom, the arrow keys to pan and `0` to fit. Use `[` and `]` or Page Up and Page Down to compare prints within the current filter. Choose a repeat with `r` before opening the print to compare just that pair. Zoom carries forward and each new crop starts centered. Esc returns to the last question displayed. This view uses the original word positions and writes no image file. It does not change marks or selections. Sensitive pages and questions without a verified word location stay closed. For a full-size page, leave this view and press `p` on the proof sheet.

In `studio review`, press `r` to browse repeated changes in the current filter. Select a pair, then a location. Each location keeps its question number, context and review state. Use the arrow keys to move between matches, `p` to save the source page and `m` to return to the filter. Opening the list does not select an edit.

The reader list in `--help` reflects the executable. Restricted Studio uses Apple Vision on macOS and bundled PaddleOCR elsewhere for `auto`. The full CLI can also use Tesseract. For `model_runtime`, check the required local helper and its execute permissions before changing the GGUF. An absent optional ranker still allows normal fallback.

PDFium can return a single printed character as two successive UTF-16 units. The native PDF reader joins a valid surrogate pair only if both positions come from the source and share the same positive ink bounds, a known font name and the same rendering mode. This can restore mathematical letters and other characters above U+FFFF. It does not determine formula order. Older parse receipts require a fresh read.

Studio does not fetch missing engines. `studio doctor` inventories local assets. `structure.installed` reports file checks only. On macOS `auto` tries the sibling Vision worker first. The full CLI can fall back to PaddleOCR and Tesseract. Select `paddle` or `tesseract` explicitly in the full CLI, or `vision`, `vision-detect` or `vision-fast` on macOS. The [restricted Mac program](STUDIO_OFFLINE.md) requires Vision for automatic OCR and disables Tesseract. It exposes only `rip`, `studio` and the desk. You can edit an existing project without PDFium. Page previews, source crops and publication checks require PDFium. Add `--transcript` to export page markers and running matter.

Run `librarian studio schema` for the running worker’s block and patch schemas. A project keeps the schemas from creation. Use the live patch schema for new operations. `insert_crop` takes a new `id`, `page`, `bbox` and `alt`. The initial rectangle selects part of the original PDF and places the picture. Use `crop` to change the source and `place` to move the result. The session `schema` action and page-scoped `markdown` require a revision. In Compare, Read and Transcript show saved text for the current PDF page. A preview stops at the page boundary.

In terminal review, `u` switches between questions and read-only Evidence when both are available. `f` cycles filters. Pending hides marked and selected questions. Inspect unaligned evidence with `studio plan PROJECT --include-alignment`. Keep those readings private. When two readings are plausible, a saved model preference can appear as `held` with a final decision of `review`. For candidates from OCR, the document or the English lexicon, Studio holds either model choice if the readings differ only by one inserted or deleted letter. Verify the source before choosing.

The `rank-only` build limits AI comparisons to local likelihood scoring. Stage it with `--rank-only` and `--inference` in `tools/package_studio.py` or `tools/package_workbench.py`. Both packagers accept `--structure-engines PATH` to include ONNX Runtime and the layout and table models. Add `--paddle-engines PATH` alone or alongside that option for the PP-OCRv6 small text detector and recognizer. Point it at the unmodified `engines` directory from `librarian engines install`. The kit includes one shared ONNX Runtime. For a second reading of held words, use `studio check-held PROJECT --edition EDITION --reader paddle`. The check makes no edits. Use `studio doctor` to check the installed mode. The Mac app checks the files listed in its Runtime inventory and rejects unexpected entries. Keep the original PDF, unreviewed `raw.md`, review records and receipts in working storage. A receipt can include source and edit details even for a text-only export.

In the desk, Ctrl+E or F2 applies a text draft. Ctrl+D or F3 saves a separate copy. Esc asks before discarding a changed draft or pending review selection. In review `p` saves the full source page, Page Up/Down scroll, and `s` selects eligible suggestions across filters after confirmation. **Check a saved edition** compares an edition with the open project.

For folder imports, Studio checks a waiting PDF's length and modification time against discovery. On Unix it also compares device, inode and change time. A difference fails that item. A check cannot freeze an open file. Use a stable input folder. The terminal uses the revision displayed when you choose Clean or Export. Refresh the project after another writer changes it.

Studio renders original crops from the verified source during publication. It ignores older `renders/` entries. Within one export it reuses the last page in memory for adjacent crops. A single crop on a raster page can use a smaller bitmap when the overlay survey is complete and empty and the map reports no native text, links, rules, fills or drawings. `studio export --no-cache` releases the page after each crop. `--text-only` skips rendering. Review `receipt.json` coverage before using the text alone.

Check `form_widget_pages`, `signature_field_pages`, `annotation_pages` and `redaction_annotation_pages` against the source. These report presence. Signature validity, field contents and comment bodies require separate inspection. Visible controls can appear as images. The text copy can omit their answers. Check `incomplete_overlay_pages` and `unexamined_overlay_pages` for gaps, including older projects. Text under marks can survive in every output. Studio does not sanitize files for disclosure.

`studio verify EDITION [--project PROJECT] [--expected-receipt HEX]` checks the exact file inventory, BLAKE3 digests and proposal consistency. `--project` also matches the source, original blocks and active revision and replays the proposed changes. A changed mark can block application without changing the text revision. Verification rechecks the receipt at the end. With `--project`, it checks all files and image digests after opening the project, then rechecks Markdown and proposal files by path. The command does not lock the edition. Keep it closed in other editors during verification. Store the receipt digest separately. Verification cannot establish authorship or transcription accuracy.

Use Ctrl+C during a CLI import to request a stop. Check the partial JSON and exit status 130. Folder results include `outcomes` and `stop_reason`. An existing target remains unverified and is reported in `failed`.

In `studio review`, `m` groups identical pairs within the active filter. Both strings, including case and punctuation, must match in the same order. Question numbers stay fixed. Mark each occurrence individually. The `s` shortcut is disabled while grouped. Press `m` again to leave the group even if it is empty. Selections and undo still span filters. The `--against` option on `studio plan` and `studio review` accepts a second Studio project for the same PDF. It provides a comparison for inspection.

For `studio clean` and `studio export`, `--image-workers 2` lets a second local PDFium process prepare the next full page of illustrations. The default is `--image-workers 1`. The extra process needs page reuse, a PDF no larger than 32 MiB and at least two page runs with a later full-page job. It consumes additional memory. A single picture can require a full page when the crop covers the page or the caption check needs pixels below the picture. The main process handles direct crops, encodes images, checks the project and saves the edition. `helper_renders` counts full pages supplied by the extra process. The option is independent of `--audit-workers` and model threads. If the image helper fails, publication stops. Retry with one renderer and a new output folder.

During `studio audit` and `studio export`, Ctrl-C requests a stop even when progress output is off. A local render already underway may finish first. Export checks again before publishing the folder. Once the folder has been installed, check it with `studio verify` if the terminal closes before confirmation.

`studio audit`, `studio clean` and `studio export` accept `--audit-workers 1` (default) or `--audit-workers 2`. The second renderer requires at least two pages with embedded OCR to check and a PDF no larger than 32 MiB. It uses a separate process and more memory. This setting leaves scanning and model threads unchanged. A failed renderer stops the check. Retry with one renderer.

The [command guide](PDF_STUDIO.md) describes Studio options, desk keys, project members, receipts and diagnostic fields. Use the [session protocol](STUDIO_SESSION.md) with `studio session PROJECT [--edition DIR]` for an interactive client. The session accepts JSON lines on stdin. It opens one verified project and services repeated page, preview, search, review and editing requests. Page reads include `source_boxes` for original block geometry, including removed blocks, alongside the current destinations. An insertion has no original rectangle. `studio inspect --page N` returns the same map.

`studio plan` supplies `plan_id` and `mark_revision`. Use these with `--plan-id`, `--mark-revision` and `--questions 1,2` on `studio mark`, `studio select` and `studio accept`. Add `--status keep|later|clear` for marking. Selection returns a patch. Acceptance commits a transaction. Clear a Keep or Later mark before accepting a reading. Send the original `mark_revision` when applying a guarded patch. The current project revision can be required with `--revision` during reread, clean and export. Clean can also check `--mark-revision`.

#### Sensitive working copies

`studio inspect` and the session snapshot give `sensitive_pages` and the reasons in `publication_holds`. Inspect one page with `studio inspect PROJECT --page N` to see its `publication_hold`. Check the original privately. Studio holds pages with covered text, redaction annotations, text on a blank preview or a missing or incomplete annotation survey. Older projects may lack the preview check. An empty list cannot certify disclosure safety.

Import and reread reports include the same holds. Treat project transcripts, previews, plans and proposal evidence as private. When verifying an edition with the matching project, `project_publication_holds` reports the project checks separately from integrity. Without that project the field is null.

`studio export` and `studio clean` stop on these projects by default. Use `--sensitive-copy` only to create an internal working copy. This permits model requests during cleaning. The desk defaults to **Back to project**. **Continue with a sensitive working copy** allows one operation. The receipt records `sensitive_copy` and `coverage.sensitive_pages`. Neither changes or removes content. Import, search, local review, preview, edits and raw Markdown remain available and can expose covered text.

#### Local clean

```
librarian studio clean checked.librarian -o proof --model-file model.gguf --profile likelihood
librarian studio review checked.librarian --edition proof
```

The example uses the bundled `librarian-rank`. In a rank-only kit use `--model-file` with the bundled helper. External executables and service options below require a chat-capable build.

The bundled scorer reserves 512 context positions across two independent sequences. A single logical batch holds at most 510 inputs, since each candidate contributes at most 255 causal predecessors. llama.cpp handles physical batches of at most 256. Per-sequence positions, the comparison cutoff and the skip policy are unchanged. The executable and model digests remain part of cache identity. Scores can differ across engines and hardware.

For a local GGUF, `--ranker PATH --profile likelihood` selects a helper that compares the likelihoods of the supplied readings. A sibling `librarian-rank` is preferred by default. `--llama-server PATH` selects local chat scoring. `--endpoint URL --model ID` sends comparisons to a selected service. Use a Unix socket, loopback or private HTTPS. `--page 1` limits decisions to the first page but exports the whole document. `studio clean --reread` accepts `focused`, `missing` or `all`. `--reread focused` first creates `proof.read.librarian` for this output name. If cleaning then stops, run `studio clean` on that project without `--reread` or `--reader`.

Clean and rereads using `focused`, `missing`, `all` or `--scan-pages` reuse cached work by default. `--fresh` skips reuse and saves new results. `--no-cache` disables cache reads and writes. Selective and Structure always run without a cache and reject `--fresh` even for plans.

Clean compares source-linked alternatives. Marked and review-only questions bypass model scoring. The separate edition includes recommendations, `review.json` and `changes.patch.json`. It does not apply the patch to the project. Review the choices before saving edits. Export and clean stage their files, recheck the project revision and publish to an unused directory.

### 6.1 Parsing

The fast PDF parser uses neighboring lines to check uncertain table cells and headings. It can separate statements with repeated year labels and keep response columns empty on captioned forms. These checks use the words, measurements and decision trees already in the parser. They require no OCR engine or model installation. In styled Markdown, table headers and printed list labels retain emphasis. Raised ordinal suffixes keep their printed position. Check inferred groups, labels and amounts against the original when a table changes shape.

| Command | Action |
| --- | --- |
| `parse SOURCE` | Parse one document and print its Markdown. A JSON summary is printed on the error stream |
| `parse SOURCE -o FOLDER` | Parse a document, or every document in a folder, and write `NAME.md` and `NAME.layout.json` |
| `records NAME.layout.json [--expect-layout HASH] [--source PATH]` | Print private table records as JSON. The optional hash checks the exact layout bytes against the receipt's lowercase `layout_blake3` |
| `records NAME.layout.json --check-bands [--expect-layout HASH]` | Compare sparse ledgers in a PDF parsed with `--words` against printed column lines and word positions |
| `records NAME.layout.json --check-schedules --expect-layout HASH --source PATH` | Compare a printed schedule with its native word positions in a PDF parsed with `--words` |
| `records --schema` | Print the JSON Schema for the records report |

The local records reader accepts a completed parse layout of up to 128 MiB. It retains original table cells and supplies tentative header paths, row roles, signed decimals and checks of some printed totals. The reader can recognize years with short footnote markers under stacked labels. Repeated measure labels under periods can supply a final heading level. A column of closing parentheses can complete adjacent signed values. The report flags inferred column extensions for review. Locate a cell by layout digest, page, element ID and zero-based row and column. Verify the printed source and units before using a figure. No automatic correction takes place. An empty review list conveys no guarantee. Treat the output as sensitive source material.

Pass `--source` to compare the original file bytes with the source digest declared in the layout. The CLI reads the file once and sets `source_verified` only on a match. A mismatch stops the command. Combine this with the trusted layout digest to bind both inputs. Check transcription and table structure separately. The portable action accepts layout text alone and leaves `source_verified` false.

**Printed schedules.** Run `librarian records NAME.layout.json --check-schedules --expect-layout HASH --source ORIGINAL.pdf` in a shell. Use a PDF parsed with `--words` and the `layout_blake3` from its trusted parse receipt. Both file checks must pass. This command can also take `--check-bands`. The optional `schedule_checks` list is separate from the ordinary tables. Each page has a review list and at most one proposed reading of a ruled heading and aligned native figures. A missing candidate means the reader declined the page. A reading can end early. Check the rest of the page.

**Mixed units.** A shared units line such as `(in thousands, except per share amounts)` can sit under distinct year headings. When each field has its own printed heading immediately above that line, `records` can address figures on a previously empty row. `mixed_units` calls for checking the full column path and row label. The amounts are signed as displayed. This fallback never scales a number, supplies a missing figure, suggests a swap or carries a unit to another page. A check marked `printed_only` compares the displayed decimals. It requires complete entries for every year under the same caption, a single named section and a total that repeats its name. The reader skips explicit share, unit, rate and adjustment labels. Even a zero residual leaves `mixed_units` in the review list.

In a two-column native table with no identified headings, `printed_prices` lists complete prices beside their row labels when a positioned PDF layout contains matching native words, a single price baseline and two supporting column rules. Marked headers, conflicting words or a possible split leading digit or sign prevent the observation. Checks are bounded and can omit observations on large layouts. The field is absent when no price qualifies. Each entry gives the zero-based `row`, `label_col`, `col`, a decimal string with two places and the printed `symbol`. The unsigned price must end with €, £ or $. A point or comma must precede two digits. Grouping may use spaces, nonbreaking spaces or narrow nonbreaking spaces. An empty cell supplies no price. The observation has no column heading, tax classification or payment role and does not participate in arithmetic checks. When inspecting an unedited table, the price cell can carry this observation as `printed_price`. The original words and punctuation remain in the cell.

Recovery under a shared units exception requires distinct, consecutive year columns. Only their own printed values can be recovered. Both this rule and the currency placeholder rule abstain when the row contains a second text label. A section such as `2022 (restated)` blocks carrying a prior year into that section.

**Printed rates.** For a single labeled row, a percentage in its own headed cell can appear in `figures` with `symbol` set to `%`. For example, `21.00 %` yields `21.00` and `(0.24) %` yields `-0.24`. The reader keeps the percent sign with the digits in the original cell. It never divides by 100, adds these rates into a total, proposes a swap with them or uses them as evidence for a page continuation.

**Checking totals.** A difference in `checks` compares the printed total with the indicated range of rows. An intervening subtotal, section change, rate or unit can make a local sum misleading. When the scope is unclear, `total_unchecked` leaves the figures available without suggesting a swap. A zero difference only describes the selected rows. It cannot certify a statement or identify missing entries.

**Several records inside one box.** A ruled band can contain two or more printed records. The reader can separate aligned labels and amounts after settling the header. It requires whitespace between rows across the occupied columns. A blank slot stays blank, and a printed dash remains a dash. Repeated date panels can share a caption even when the later panel shows only the first items of a longer list. Check `section_rows` for the printed date and the caption.

**Printed heading groups.** When the same sequence of distinct labels repeats, a centered heading can name each whole group. The reader checks whether the printed words fit one title and keeps separate years apart. It can also separate a pair of names printed above aligned amounts and percentages. Inspect the resulting `columns[].path` and follow `header_cells` back to the print.

**Underlined financial schedules.** A heading and its total can have one short underline per participating column. The reader checks the right edges of the values against those marks, keeps the original column numbers and tests that both schedules describe the same ordered series. Notes outside the records remain separate. The page can still contain other tables.

**Split footers.** A date at one corner and a credit at the other can interrupt adjacent columns. When both marks cover a single isolated line of original text, the reader can reunite the line after the body without changing either entry. Text inside an image or table keeps its existing owner.

**Schedules in one frame.** A slide can show two schedules inside a single border. Matching painted strips, shared column labels and complete rows of centered values can recover each schedule independently. The reader keeps spanning titles and the original row labels. A conflicting image, figure caption or explicit word assignment takes priority.

**Table headings on separate lines.** A predicted row can hold the second line of every column name. The reader checks ink alignment, the separation before the amounts and two rows of figures before joining those labels. For a wide comparison heading, independent printed rules and repeated period labels beneath them can support splitting a single proposed cell. The original text order, periods and amounts stay visible.

**Forms with a transaction grid.** A page can show several labelled answers immediately above a ruled record. When the page model combines them, the reader checks the separate form region, visible text, printed lines and alignment of the column labels. It can restore the record and a printed summary beneath it without calculating a value. An uncertain boundary keeps the original reading.

**Labelled fields.** A narrow strip near the top of the page can contain several bold keys followed by their values between two horizontal rules. Each pair stays together in reading order after page headers and table continuations have been resolved. A printed divider, uncertain typography or another reading in an apparent blank can keep the original grid. An empty trailing value is never filled by inference.

**Letters beside measurements.** A printed result can share one tall cell with a letter annotation beside several separate rows of descriptive text. The reader checks the actual drawn boundaries and the spanning column heading before treating repeated number and letter pairs as one cell. A new value on a later line prevents that merge. The original word references stay in the cell. Printed column labels in shaded bands stay above the first section. If the sheet also prints one record number and a series of amounts with units in the adjacent frame, the number can span that record and each amount stays with its unit. Border geometry, the placement of every word and consistent headings must support these parts independently.

**Separate schedules.** If one inferred region covers two distinct ruled tables with text between them, the reader can restore both grids together. The intervening note remains outside both. Narrow repeated underlines in one value column can otherwise join unrelated schedules. Inspect the source page for ambiguous layouts.

**Raised references.** A small parenthesized reference printed just above and to the right of a short table label stays after its label. The cell retains both original word references for inspection.

**Paired dashes.** In a damaged row label, Reading can show two printed dashes
where OCR saw a single separator between alphabetic words. The table's
`paired_dashes` list links that OCR word to the two boxes under
`native_measurements.dash_pair`. The check excludes figures, headers, edited
cells and all columns beyond the first. The cell trace calls this `paired_dash`.

**Dots in a table.** Some damaged PDF fonts encode each printed dot as a hyphen.
In `studio inspect --tables` and the records export, `dot_leaders` gives the row,
column, original page word and measured count. Check `native_measurements.dots`
on that word for the individual marks. A cell trace reports `dot_leader`.
Reading shows the dots in an unedited cell if the complete run fits that one cell
and has no competing print. The raw words, transcript and cell owners stay intact.
Dots never supply a zero, a sign or an amount.

**Raised digits in tables.** Reading can display a separate footnote digit beside a year
as `2025 <sup>1</sup>`. Studio checks the saved span and the position of the smaller
digit against its neighbor on the same line. The transcript, header path and editable
cell keep the space and both words. Saving a cell explicitly uses your literal text.
Undo restores the measured display.

**Inspecting the current tables.** Run `studio inspect PROJECT --page 1 --tables --words` to get the editable blocks, original word positions and visible content tables at one revision. Each table has column paths, rows, figures, arithmetic checks and any amount holds. Use the table’s `element` ID with `studio trace-cell`. Add `--revision TOKEN` to refuse a stale read. Get the token from `version.revision`. Changed cells keep their current text and lose the original word claim. Page inspection does not infer units from nearby paragraphs or carry column headings across pages. It contains document text. Use the summary without `--page` for review counts and addresses.

**Exporting disputed amounts.** The Studio project summary, export and clean reports include `amount_review`. The edition receipt stores the same list in `coverage.amount_review`. Each affected page has its one-based `page` and zero-based `words` for unresolved table amounts. A joined reading uses the first word. An empty word list with `incomplete` set means the table check could not finish. Pages without these findings are absent. Other values can still be wrong.

Reading marks these cells with “Unverified amount” and identifies tables on a page with an incomplete check. The raw text and Transcript keep the original wording. Desk offers a working copy. Use `studio export --fail-on-disputed-amount` to stop before creating any output when the list is nonempty, including for Transcript and text-only export. Returning a corrected cell to the original text restores its source check. `studio verify` reports the list or null for older receipts. With `--project`, it also checks a recorded list against that revision, including proposed changes.

**Native numbers in damaged fonts.** A visible digit can look valid even if the PDF draws a different digit. With positioned words, Records and the Studio cell inspector withhold figures and total checks that depend on unresolved native numbers in a damaged font on the same page. The check counts excluded undecodable words as evidence of font damage. A retained native number can still need review after OCR. Look for `damaged_native_number` in table review and `damaged_encoding` in `amount_holds`. The two word addresses are identical for this reason. Compare the original page with `studio check-numbers`. A cell correction replaces only that cell’s source claim.

**Disputed amounts.** On a positioned PDF page with an unreadable font, a raised prefix can look like an extra digit. Repeated source shapes can also produce opposite OCR signs. Records and the cell inspector keep the text and identify both readings by page-local word index in `amount_holds`. The check covers accounting parentheses, signed currency values and split comma groups joined within one cell. To flag opposite signs, it compares exact magnitudes within the same currency or unit. Grouping commas and trailing decimal zeros do not distinguish equal amounts. This comparison leaves the printed text intact. A held cell cannot supply a numeric figure or a total check. Compare it with the printed page before using the amount.

**Checking a disputed reading.** A repeated source character read as different digits triggers review even when no other examples are available. The inspector checks the page’s original table readings together and treats edited cells separately. The reader can separate a leading footnote or corroborate the sign already present in an OCR value when each character has matching examples from three distinct strings on separate lines of that page. The figure carries the observed spelling, numeric text and source addresses under `optical_check`. It stays out of sums and swap suggestions. The saved cell keeps the original OCR. A grouping correction requires the tight box of the actual mark and three measured examples with the same printed descent. If the PDF gives no font name, a separate `native_measurements.anonymous_mark` can support a suggestion. The three marks must also match its width and height above the baseline. Check `comma_evidence` on a grouping hold for the witness words and rows. The amount remains disputed and supplies no figure. Check the printed page before correcting the cell. Three other rows must use grouping in that column, with no other dotted numeral there. A clear competing dot or an opposing sign prevents this correction. Older layouts without glyph measurements retain the questionable reading for inspection. Studio keeps measured leading superscripts in `native_measurements` on damaged fonts without changing display styling. The extra glyph scan may stop at its limit. Previously measured leading runs still count. A damaged character elsewhere in a token does not hide a clear dot at the disputed position. An edit can withdraw support for another amount. It cannot erase a conflicting observation on the original page or a decimal in the original column. A missing OCR confidence score stays unknown on reopen. Such a page cannot corroborate a disputed figure. Check numbers and comparison details distinguish an absent OCR score from a measured zero. Comparison JSON omits the score when unavailable. You can return from a number check to its source cell even after editing a different cell in the same table.

In a run of API index entries, styled Markdown keeps the comma between a dotted identifier and its page number outside the code span. The layout retains the printed text and its original font ranges.

On dense scanned pages, plain paragraphs can join short English words split the same way on at least four lines with the intact word on at least three lines. Only the space changes. Only upright words in plain paragraphs qualify. Captions, tables and words split across columns or pages supply no evidence. A possible fragment cannot also count as an intact word. The reader skips hidden text layers and runs of four closely spaced alphabetic pieces of one or two letters when at least two are single letters. The original words stay separate for selection and review. Editing the separator preserves an intact code name. Replacing the identifier removes its old styling.

**Recheck a disputed amount.** Studio’s Check numbers and `studio check-numbers` include unresolved OCR amounts in visible, unedited cells even at high confidence. The plan exposes the reason and page-local positions in `dispute` without transcribing the value. Request the two local crops to compare readings before making a separate edit. Both crops cover the original scan and the full damaged span, including a potential sign. In a sign conflict each reading must reach the first and last estimated character centers of the damaged word. The reader divides the span into equal parts by character count, with a minimum of two parts. A reading that misses either center leaves the comparison inconclusive. Desk shows Held beside a disputed result even when the readings agree. For a split amount choose its first word. The plan identifies the second owner in `continuation` and reports the combined `scan_bbox` and required `target_bbox`. Overlapping live text prevents a comparison.

**Dates above grouped rows.** In `section_rows`, an outer date can precede a subgroup. The cell trace treats both links as inferred. Successive panels start with bold or italic headings, with consecutive years or the same month and day in consecutive years. An explicit `FY 2024` or `Fiscal Year 2024` heading can also qualify when a scan lacks font styling. The same prefix must recur with consecutive years. A dated label in the first column interrupts fiscal grouping even when a qualifier in a separate cell makes the row look like data. A competing year under an explicit fiscal heading raises `unresolved_row`. The panels must share at least two labels with numeric entries and the same final label. A blank, a note or an unresolved row inside a panel blocks the extension. Check `inferred_period_section` and compare the headings with the page.

**Crossed-out lines in scans.** On pages read entirely by OCR, a long strike can drift across bold letters. Librarian checks consecutive words for a thin, connected band of ink and keeps a separate underline intact. A strike may begin up to two pixels inside the first OCR box on bare paper. The ink must stay connected across words. Where the last OCR box extends slightly beyond a strike, the detector checks for bare paper just inside its edge. If OCR joins two bracketed groups, the detector needs a visible gap between characters near the measured stop before it can strike only the first part. This changes styling only. Check names, dates and cancellation status against the original scan. Partial, faint or isolated marks may still be missed.

**Punctuation in exported text.** When a form blank or a printed comparison can stand on its own, Markdown can keep the literal punctuation. For short, self-contained headings, list items, captions and paragraphs, Librarian checks both CommonMark and its reading dialect before dropping escapes. It compares the complete text and markup events. Continued or stacked text, links, code and table cells keep the conservative rendering. The source text, styling spans and word positions stay intact.

**Raised references in table cells.** For a positioned native PDF, `records` can separate a raised reference from the signed amount beside it under its own printed heading. The cell keeps both words and all its styling. The figure can identify the reference and amount separately in `reference_words`, a pair of zero-based page word indices in that order. A raised reference before a parenthesized asterisk mark can leave neighboring figures readable without creating an amount for the mark. These additional readings carry `raised_reference` and `ambiguous_amount` review flags. They do not enter arithmetic, row classification or header inference.

**Raised references in schedules.** A raised digit before a printed marker cannot establish an amount. In a ruled band with a two-line label, the reader counts occupied columns after separating raised references. It checks alignment against the main figures and keeps both label lines separate unless every field fits and the references lie inside the band and their own columns.

**Printed placeholders.** A currency sign followed by an em dash or a complete `(*)`, `(**)` or `(***)` marker stays in its own headed cell. The parser assigns no number to the marker, even if a note describes its meaning. The report keeps `ambiguous_amount`, leaves that row out of arithmetic checks and can still address amounts under other headings. An isolated currency sign or an unowned delimiter can still withhold all the figures on that row.

**Reviewing a ruled table.** With `records --check-bands`, `band_frame_conflict` means the frame bounded by vertical rules and the table’s text includes a word center outside the table’s assignments. Check the original page for an omitted row, a detached sign or incidental overlap. Librarian withholds the extra band reading and leaves the extracted records and sums alone. This check cannot see missing tables or omissions outside that frame.

**Paired columns in a ruled table.** Two or more centered group labels can each cover the same two printed subheadings. The native reader keeps those parent spans when full-height rules, repeated headings and aligned numeric values establish the split. An empty strip stays empty. Dashes, ellipses and explicit absence codes such as `N/A` can occupy a known position. They supply no numeric evidence. Each entry must fit its row. An ambiguous label column or an amount split across parentheses prevents this split. If the positions disagree, the ordinary table reader still handles the page. Review the group and row labels before using a value.

Column paths index the shared headings from outer to inner. Word positions, heading indices and slots count from zero. Each row gives its label, any preceding lines on the label side in `lead_in`, and a slot for each column. A null slot has no assigned word. A marker records printed punctuation or a placeholder. Neither implies zero. A small preceding reference can appear under `raised_prefix`. Check it against the source along with signs, unit labels, dates, page breaks and repeated row names. Keep the result private.

The portable JSON API accepts schema version 1 and an action with `type` set to `table_records`. Supply the complete layout as the string `layout_json` and optionally the expected digest as `expect_layout`. Use the exact text including the final newline. Set `check_bands` to true to request independent checks for sparse ledgers. When supported, `band.links` associates label, header and amount word indices. Inspect unpaired words and any disagreement with the original cells. The ordinary request size limit also applies. The result uses the same `librarian-records-v1` format. A failed projection returns `invalid_layout`.

The following options apply to `parse`.

| Option | Meaning |
| --- | --- |
| `-o`, `--output FOLDER` | Folder for the results. Required when the source is a folder |
| `--create-output` | Create the folder if it does not exist |
| `-r`, `--recursive` | Include subfolders. The results folder repeats them |
| `--furniture` | Keep running headers, footers and page numbers in the Markdown |
| `--page-markers` | Write `<!-- page N -->` before the first element of each page. No marker is written where a paragraph runs on across the boundary |
| `--plain` | Omit bold, italic, code and link markup and picture markers |
| `--words` | Add positioned words, fonts and bookmarks to the JSON. Applies to PDF files |
| `--ocr[=standard\|selective\|multilingual\|careful\|tesseract\|scan-layers]` | Read scanned pages with a local OCR engine. `careful` also reads doubtful lines with a local vision model and is much slower. See below |
| `--ocr-language PACKS` | For `--ocr=tesseract`, name installed packs in priority order, for example `mar+eng`. Omit this option to use `processing.ocr_language`. |
| `--llama-server PATH` | The `llama-server` program that careful reading starts |
| `--structure[=routed\|all\|careful]` | Find tables and page structure with the local models. `routed`, the default value, reads the pages that hold a table or an image; `all` reads every page. `careful` reads every page and also reads the tables with a local vision model, which is much slower. See below |
| `-j`, `--jobs N` | Parse N files at the same time, from 1 to 256. The default is the number of processor cores, or fewer when the free memory does not allow for them |
| `--timeout SECONDS` | Stop reading a file after this time without progress, from 5 to 86400. The default is 300 |
| `--replace` | Replace results in the output folder that differ from the new ones. Without it a different result is reported as a conflict |

The formats read are listed in section 2 of [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md). A folder holding no such file is an error. Files whose name begins with `.` or `~$` are passed over, and files of other kinds are counted at the end of the run by extension.

**Names.** The results of `NAME.EXT` are `NAME.md` and `NAME.layout.json`. Where two sources in one folder have the same name before the extension, the results of both keep the extension, as in `NAME.pdf.md` and `NAME.docx.md`. A name longer than 200 bytes is shortened and ends in eight characters of its digest.

**Workers.** Files are read in separate processes of this program, so a file that ends a process does not end the run. The workers receive no provider key from the environment. A file whose worker ends unexpectedly is tried again in a new one. The new worker does not draw short pages to check them (section 5 of [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md)). A file that exceeds the memory of one worker is tried again alone, after the others. If a PDF also fails then, or makes no progress for the time of `--timeout`, it is read once more without OCR and models, and the result carries a note. A file that still fails is reported as a failure with the reasons. Memory is measured on Linux, macOS and Windows.

The processor cores are divided among the files in hand. When no file is waiting, idle workers are ended and their cores and memory pass to the files still being read. A worker with more than one core reads several pages of a PDF at the same time with OCR and with the models, as far as the memory allows, about 1 GB for each further page. The results do not depend on the number of pages read at once.

**Continuing.** Use one writer in each results folder. Keep `librarian-parse.jsonl` beside the results. It records successful publications and failures. A verified restart checks the source, settings, parser revision, platform, runtime files, reader and both result digests. A result that depends on the system Tesseract installation runs again. Only a retry without a limitation can automatically replace a limited result. The recorded settings, program and source digest must match. Each member must match its recorded digest or the new reading. A layout can differ in parser timings alone. This allows a retry between the two writes. An explicit `--replace` permits replacing a conflicting result. It does not force a verified result to run again.

Ctrl+C finishes the files in hand and returns status 1, even during the final file. A second Ctrl+C stops at once. Repeat the command to continue. A restart can repair a truncated final record. A damaged complete record or a linked output stops the run. Keep any private staging folder left by an interruption until you have checked its contents. New runs never scavenge old folders.

A repeated parse without the record reuses matching outputs and completes a missing member of the Markdown/layout pair. One unreadable file does not stop a folder. With `-o` and `--json`, each result prints as one JSON line after its group is recorded. The `reader` field identifies the selected local OCR engine, or is null. The order can differ from folder order. Without `-o`, `--json` and `--words` have no effect. The exit status is 1 if any file failed or the run was stopped. The separate source checkout tools `tools/bench/benchmark.py` and `tools/bench/tagged.py` require a complete parse into a new or empty destination outside the inputs. For the comparison options and aggregate `report.json`, see section 7 of [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md). With a source build, run `librarian engines install` once before the first PDF is parsed. See [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md).

Without `--ocr`, qualifying raster regions are reported as needing OCR. With the option enabled, the parser reads those regions using the bundled engine or installed Tesseract. The Tesseract language is `processing.ocr_language` or `en` without a configuration. With no engine available the parser reports the unread regions. It retains native text and adds positioned OCR words where they have no native counterpart. The route reports recognized text, detected table grids and regions where no text was found. The summary and JSON lines hold the count `ocr_pages`. Text output adds “Pages read by local OCR: N”.

**Trace a selection across revisions.** Use `librarian studio trace-span PROJECT --revision REV --page PAGE --block ID --start A --end B` with the revision and text from `studio inspect`. Select complete words. Count UTF-8 bytes from zero in the block or, with `--row R --col C`, the physical cell. B is exclusive. The page is one-based. Row, column and word indices start at zero. The JSON session supports the same fields in the single-project `trace_span` action under `at`.

Add `--against OTHER --against-revision TOKEN` on the command line to follow the selection into another saved project for the same source PDF. Both revisions must match. The reader checks the page transform, original word slots, readings, origins and boxes. It replays all text in each affected block or cell and rejects ambiguous owners. `selections` follows the requested word order and can split across new blocks. Check `edited` even if all the text matches. A location can match a retyped passage. This report grants no edit rights and carries no earlier approval forward.

The `librarian-span-v1` report includes original word boxes in display points and a BLAKE3 digest of the page’s text-only Reading Markdown. `reading_bodies` locates whole emitted groups in that page. `reading_bytes` locates the exact half-open interval in that page, including escapes. The interval can have a different length from the original. The renderer tracks source offsets through joined paragraphs, list labels, headings and compact contents rows. If it cannot reproduce the entire body and both endpoints, the field stays null. In a session, use `markdown` for the same revision and page with `include_ranges` set to true. Check the digest before slicing. Keep page offsets separate from file offsets. The trace rechecks the saved history, block map and source before returning, including on a session read. Use `trace-cell` for financial evidence and holds.

**Trace a saved cell.** Use `librarian studio trace-cell PROJECT --revision REV --page PAGE --block ID --row R --col C` to inspect a single table in a Studio project. Read `REV` from `version.revision` and `ID` from the table block in `studio inspect`. Pages start at one. Rows and columns start at zero. For a merged cell, use its upper-left address. The private JSON contains the saved text, source boxes, possible row label, section rows and local headings. A sign and its digits may occupy separate cells. Edits can change these associations. Check the source before relying on a value. The command leaves the project unchanged.

**Measures beside year series.** Under a Year heading, a bold series name and an italic measure in parentheses can occupy several rows in the first column. For consecutive years, `records` can link each data row to those printed rows in `section_rows`. The table then carries `inferred_period_section` for review. Read the linked cells in order. The original cells retain any footnote.

Under a right-aligned heading, a row label followed by at least two distinct years can identify a header even without a spanning cell. For this inference, each printed year must carry a single letter in parentheses. Two numeric body rows must follow within the next 16 rows. The column path retains the printed note.

**Reading account balances.** Two labels with a shared left edge can have their amounts in opposite columns. The reader separates them when each label has an amount on its own printed line and leaves the other side empty. Horizontal rules can separate a pair of totals from the previous row. A margin heading beyond a page divider stays in the surrounding text when the table rules stop at the divider.

**Word order inside a table line.** When dividing a line at column gaps, the reader checks that every part contains words in source order. If two gaps point to the same word or the positions run backwards, it leaves the line intact for the rest of the table analysis.

**Consecutive statements.** Librarian checks a proposed grid against visible native text. It can keep separate schedules with distinct headings and different column counts only if they account for exactly the same words. A missing column heading can also be separated from its neighbor when every body cell agrees and the printed amounts support both headings. Some financial statements share column positions across consecutive tables. Librarian can separate them when the page shows a new set of headings between rows of amounts. It also checks for short underlines that cross wider tables and for titles or notes inside a detected grid. If part of a stacked heading has lost its row boundary, the reader uses an intact group of matching labels and the positions of the amounts below. The words in the repaired heading come from the original group. Check the split and the heading paths against the page before using a figure.

**Currency signs.** A PDF can map a printed euro sign to the generic currency character `¤`. The reader recognizes TrueType subsets with the 1.0 header or the classic Mac `true` header. For either header it checks a small embedded subset for one named Euro, an open bowl and two separate bars, and a unique match to the measured ink. A conflicting or unsupported glyph stays as mapped. Neither the nearby amount nor the document language determines the currency. With `--words`, `currency_signs` keeps the source scalar, position, font digest and proposed reading in the same format as `tabular_digits`. Check the original at each `currency_signs` finding before using any amount.

**Tabular digits.** A visible native word can contain a painted digit that its PDF maps to punctuation or an unreadable character. For a supported embedded CFF font, Librarian checks all ten named digits against their tabular variants. A reading needs a matching outline and a unique digit at the measured bounds. The parser leaves ambiguous cases alone. With `--words`, `tabular_digits` on the word lists the corrected UTF-8 byte offset (`byte`), PDFium character `index` on that page, original Unicode scalar as an integer (`original`), proposed digit (`value`), page rectangle (`bbox`) and font digest (`font_blake3`). Studio groups these positions in a `tabular_digits` finding. This local check needs neither OCR nor a model. Inspect the printed values before relying on them.

The reader captures the word and insertion byte after deciding whether a space, line break or change in visibility starts a new word. A skipped PDF character or a supplementary character can otherwise change which of two identical symbols receives a digit. The reported byte addresses the corrected UTF-8 word. The source index continues to address the original PDF text layer.

**Fast parsing and selective OCR.** The command `librarian parse` checks visible strokes on qualifying searchable scans. A hidden text layer supplies the words. Stroke measurements on that layer use half a pixel of edge allowance and require a stronger change in stroke weight for bold text. The parser can recover bold, italic, underline, strikeout and highlight marks. It keeps the original words, positions, source font indices and visibility flags. With `--words`, an optional `ink_font` index identifies a face inferred from the image. This step uses PDFium and needs no OCR installation. A scan without a text layer still needs OCR.

In the terminal, press **a** on Home, then open **Local OCR**. The choices are **Off**, **Standard**, **Selective**, **Multilingual**, **Careful**, **Tesseract** and **Scan layers**. For **Tesseract**, join installed pack names with `+` in priority order. The saved form remembers the reader and pack order. A saved check mark from an earlier version means **Standard**. Press Esc in the picker to keep the old choice. With missing engines, **Stay offline and return to Parse** is selected first. Only **Download engine files and continue** requests installation. Prepare the vision files for **Careful** separately. It also needs a local `llama-server`. **Multilingual** requires Paddle, Tesseract, `osd` and a supported language pack.

Use `librarian parse scans.pdf --ocr=selective` for a mix of typed pages and scans. This command-line option uses the same local reader as `--ocr`. It checks the existing text coverage before reading large raster regions. On text-rich pages it generally skips small images. When reading a large scan, it also checks for a separate, aligned strip above or below it that lacks text coverage. This can recover a letterhead or contact details. A skipped image can still carry text and remain in the review queue. Use `--ocr` for exhaustive raster reading. Use a fresh output folder for comparisons across builds.

For search or speech, use `librarian parse input.pdf --link-labels -o out --create-output`. Markdown keeps visible link labels, printed addresses and inline emphasis. Link destinations remain in the layout JSON. Omit this flag for clickable Markdown. The flag has no further effect on plain text.

The fast layout pass checks OCR blocks in cased scripts with the existing heading classifier. Clear numbered headings and large display titles have separate protection. Text in uncased scripts keeps the existing layout rules. In English OCR prose, two nearby fragments can form one word when their placement, style and dictionary evidence support the join. The original boxes remain separate in the word map.

**Terminal block editor.** On macOS and Linux, entering Blocks checks that the selected folder and block map still match the open project. If an image action detects a changed revision, a replaced project or an incomplete publication check, Studio reports it and tries to reload without repeating the action. Edits change project history and leave the PDF untouched. After a successful save, undo or redo, the terminal block editor displays the committed revision directly. If another operator saves after you, your next change stops on a stale revision and the editor reopens the project. Check the reopened text before trying again.

**Clipped chart text.** On the single-page reading path, Librarian can retry a group of up to eight direct text objects when the group, its children and the printed characters lie entirely outside the group’s own clip. It checks the page before, during and after omission, then requires independently visible ink for each retained nonspace character in a Form. An ambiguous result still stops the reading. This retry never authorizes edits to a Studio project.

**Index continuations.** Within a column with an established subentry indent, a deeper hanging line can finish a long entry that lacks a reference. A complete entry or a cross-reference keeps its boundary. The original word addresses stay in reading order.

**Page frames.** When a shallow divided header sits above a single region of running text, a border can look like a two-row grid. Librarian leaves the body with the paragraph and list readers when multiple text regions and full lines agree. A competing table or form region keeps the grid eligible.

**Revision checks.** Librarian keeps a split only if its normal line reader confirms an underline on one side and a strike on the other in the expected order. When some pairs are ambiguous, Librarian restores their original words and checks the remaining splits together a second time. If any of those checks fail, it restores the original page. Each accepted piece keeps its own range of original characters for subsequent checks.

**Printed revisions.** During PDF parsing, when a deletion touches an insertion inside a word, Librarian can separate the two at a measured glyph boundary. It requires a meeting underline and strike, matching native characters and distinct ink on each side. Both printed strings stay in reading order. This does not accept the revision or change the original Studio map.

**Native glyph measurements.** When a character needs more than one style check, the parser reuses its measured transform and paint mode. It checks the next character independently, including its clipping path.

**Bengali word boundaries.** When two local reads identify the page as Bengali, the reader can check a weak Devanagari word against the original pixels. Both Bengali readings must agree on the letters, occupy the same unique position and fit the printed ink at two scales. This check skips numbers and punctuation. It keeps the original coordinates and confidence, and flags the word as reread.

**OCR lines and spaces.** An upright OCR line can contain words with different ink heights and no measured baseline. For reading order, the parser can fit a common baseline to nearby words on the same observed line. It checks their alignment and spacing and stops at vertical rules. Existing measured baselines and the original word boxes stay intact. The parser uses the original observations when deciding whether to join parts of a word. In OCR prose a short initial fragment can use another visible occurrence of the whole word. A lone lower-case letter before a dictionary word can also use both surrounding spaces on the same line if each space is distinctly wider than the suspected break. A turn of the page alone cannot trigger the fit.

**Rejected OCR strips.** A Paddle reading can return words and also reject empty or low-scoring strips. In a retained raster placement, `rejected_strips` gives their bounds on the original page. If the parser deskewed a scan, it maps each box back to the displayed crop and clips it to the visible area. An empty list means this reading rejected no strips. A missing field means this evidence is unavailable. The boxes can include decorations. A detector can also miss text. The parser keeps the placement status, stores no rejected text and adds no words or separate placements for these boxes. Focused word probes and readings replaced by another engine omit the field. Cached Paddle readings use a separate key for this evidence. Existing projects remain readable and keep their old observations. Accepted whole-page OCR for an undecodable font stores the same evidence under `recovery_rejected_strips` on the page. A layout warning counts undecodable word boxes with no substantial overlap and those with only weak OCR. An overlap must cover at least half the smaller rectangle. A confidence below 0.75 counts as weak. Neither an overlap nor a high confidence establishes transcription accuracy.

**Printed hyphens.** OCR can report a hyphen at a line break inside a file reference, a compound name or a model number. Reading uses the next fragment and evidence elsewhere in the document to decide whether the mark belongs to the text. A line break alone cannot establish the spelling of a name. Check critical identifiers against the page.

**Numbered sections.** A numbered list label can continue a section sequence on the same page. Two consecutive labels must have similar type, position and indentation. Each must introduce its own longer paragraph. One must already be a heading. A list of short consecutive entries does not qualify.

**Section weight.** Heading rank accounts for bold, italic or underlined type across the title after a plain section marker. The marker and the original emphasis ranges stay in the block. A short unnumbered heading in capitals that ends with a colon keeps its capital-letter rank when the next two headings on that page use the same numbering style. A full English date such as “Thursday 11 May 2023” or “May 11, 2023” takes its rank from the surrounding typography. A sequence of dates in the same style stays at one level. A centered group of bold opening lines can sit above repeated underlined section labels in the same face. Each printed line keeps its own text and location. Aligned bold section labels can share a level across a mixed-case value or consecutive letter markers. Long leading blanks for signatures remain in the text outside the outline. When a centered title includes a single date, two matching bold headings at the left margin help distinguish the title from the sections below it. When two other heading groups on the same page agree in type size and layout, the reader can recover a numbered heading or a pair of titles in the same style.

**Facing table borders.** The parser checks whether two grids share a divider or simply repeat the same row heights. Matching drawn ends above and below a gap keep inferred dividers inside their own grid, including when the side borders stop just short of a heading. A printed line across the gap takes precedence. Upgrading refreshes saved folder results.

**Tiled table borders.** Some grids mix thin lines with heavier dividers built from narrow filled rectangles. The reader follows the heavier dividers when small painted junctions meet their ends along both axes. It checks for thinner corners where rows meet a section title. The original line and fill objects remain separate in the page map. Earlier folder results are refreshed.

**Stacked column labels.** If a row of narrow cells below group headings carries tall stacks of short labels above compact records, the column paths include that last tier. The text and the order of the source words stay intact, including spaces between stacked characters.

**Cropped numeric schedules.** A table model can miss the left side of a schedule. The reader checks the printed column titles, right edges and baselines through every row, including gaps in the sequence, before extending a table over a missing amount and its row label. A second table or a dividing rule limits the search. Older folder results are refreshed.

**Labelled amounts.** A block of short labels ending in colons with aligned amounts on the same lines can share the page with a title or a schedule. In a separate band with clear space above and below, the reader keeps each value with its own label. The written amounts and their positions stay intact.

**Illustrated columns.** A single OCR word can represent a full line of Chinese, Japanese or Korean text. When paragraphs on opposite sides have been mixed, the reader can use line length and source regions to restore the columns. An isolated title above a fresh pair keeps stacked sections apart. Pages with predicted tables, indexes and forms skip this extra pass.

**Unlabelled typefaces.** Some PDFs describe the bold and regular text with the same font name and no weight. During detailed extraction the reader can compare embedded outlines before grouping those fonts. Separate font resources with similar strokes still share one style. The folder command refreshes older readings.

**Records below form fields.** On a schedule with a ruled title and separate key/value groups, the final band can name the columns of a longer table below. Librarian checks the headings against repeated records, keeps empty columns and places notes and totals on their printed lines. Conflicting geometry or incomplete evidence leaves the existing readers in control.

**Overlapping index columns.** Long names can extend into the neighboring column. When both native columns descend in order and repeatedly pair labels with indented page references, the extractor follows that order across the overlap. A printed page reference closes its entry even if the next column starts with a lowercase name.

**Worker memory.** Keeping a PDF reader open saves model startup time. CPU sessions for layout, table structure and local Paddle OCR now release temporary tensors without an arena for each model. The reader still keeps the model weights open. Peak process memory depends on page size and the operating system.

**Contents grids.** Some indexes have separate cells for an entry number, its title and a page number. Studio can keep those columns and the section headings that span them when repeated cell backgrounds agree with the printed alignments, a ruled page label and ascending page numbers. A short wrapped title stays in its original row. Row shading alone leaves the index as a list.

**Section spacing.** Separate headings can share one detected section. A blank line and a change of margin let the reader keep their individual positions. Wrapped headings with ordinary leading stay together.

**Clipped copies.** On a single upright PDF page without annotations, the reader may recheck a text run that produced no visible ink on two backgrounds. The run must lie entirely outside its own clipping window. The reader checks for covers a second time with fully clipped objects inactive. It compares the rendered page before, during and after this inspection. Reading resumes on the restored document only when each surviving glyph matches its original page object, character and geometry. The comparison uses a bounded number of object and character pairs. The reader keeps excluded positions out of fraction and Unicode lookahead. The page map records the count in `omitted_clipped_runs`. In `clip_reading`, `trigger` identifies the run, `objects` lists the clipped objects and `characters` lists omitted character positions. All three use original zero-based PDFium indices. The page requires review. The original PDF remains unchanged. This inspection cannot certify redaction.

**Shared chart keys.** In side-by-side bar charts, two series can use the same legend in several panels. The first panel holds both printed labels. A shared header in a later panel stores the original column in `legend_col` within the same row. Raw addresses are zero-based. Only the original cell holds the text, words and styling. The table renders the current labels in each panel. Select the printed cells to edit them. The terminal displays one-based addresses. Clearing a label leaves the header in place. A reference cannot accept an independent edit. Inspecting a reference keeps its address and links to the printed cell. The reader requires printed amounts, including explicit zeros, and checks the bars against both series and each panel.

**Styled chart values.** Raw Markdown uses an HTML table when a figure contains styled numbers. Emphasis stays visible and readers can copy the numeric cell text without carrying the formatting marks. The editable cells keep their original print, including unlabeled gaps.

**Unused schedule space.** A shaded span can occupy several days of unused space. The reader keeps one blank when the header paints a single span, populated rows surround it and no printed divider or separate value appears inside it. Printed dates, explicit zeroes and totals keep their own cells.

**Stacked percentages.** A chart can resemble a table even when the first grid mixes up its columns. For horizontal bars with a two-row color key, the parser checks the printed scale, legend, category labels and individual numbers against the visible bars. A neutral remainder without a printed number stays blank. The table keeps a link to the picture and the numeric labels retain their emphasis. A paired grouped chart and stacked breakdown can also share a table when both diagrams identify the same categories and the printed aggregate matches the detail.

**Printed chart values.** A grouped percentage chart can supply an editable table next to its picture. The `source_figure` field links that table to the original picture. It retains category names, legend labels and printed percentages with their original word coordinates. The scale stays with the picture. Color keys, bar geometry and a regular scale must corroborate each label. If any value or association is uncertain, the picture retains its original text. Bar length never supplies a missing value.

**Isolated unreadable ligature.** With Paddle OCR enabled, the parser can check one gap in an otherwise alphabetic native word against a high-resolution crop. Only `ff`, `fi`, `fl`, `ffi` and `ffl` may replace the missing character. The surviving letters, position and case must agree. The crop must cover both the original and observed positions in the same verified page coordinates. If other readers leave this slot unresolved and a requested optical check cannot run, `unread_pages` includes the page. A rejected observation leaves the original in place. The word keeps its slot and receives OCR origin. It still counts as an embedded word when detecting invisible text layers. `pages[].ligature` stores the original, the optical reading, the position of the gap in UTF-8 bytes and the reader evidence. Review it against the print. OCR off leaves the original untouched.

**Text behind a filled area.** `covered_text_pages` in the parse summary lists the pages where the reader excluded covered words. Check the visible page before relying on a blank field. The PDF and `--words` layout can still contain the underlying text. Keep both private. An empty list does not establish that a document is safe to release.

**Blank preview with a text layer.** When the pale lettering check sees an entirely white page despite extractable text, `blank_text_previews` in the parse summary lists the affected page numbers. Studio holds pages marked `blank_text_preview` for private review. A transcript can reveal words that nobody can see on the page. Check the original in another local viewer. `studio transcript` refuses the document and `studio export` and `studio clean` require the internal copy option. Raw project files can still contain the words. A renderer can miss a whole group of graphics. An empty list means this check raised no alert. It runs only when the page needs a pale ink check.

**Reader provenance.** In the parse JSON summary, `engines` maps each reader or model to the number of distinct pages on which it ran during the reported attempt. For example, the configured reader may be Paddle while a native PDF uses only PDFium. A call can check another reader’s work without supplying the final text. Repeat calls to a reader on one page count once. An office document parsed directly has no PDF reader entry. Reused results retain the original attempt’s counts.

Use a workspace and output folders outside saved Studio projects and editions. A new batch checks its planned destinations before creating `librarian-parse.jsonl`. Configuration changes require an ordinary file outside a project or edition. On Unix, use a configuration file without hard links. If an engine update and restoration both fail, keep the backup identified in the error.

Queued work requires UTF-8 source and destination paths. When a native path in an edition or Studio output report has no Unicode representation, its JSON value can be an object with `display`, `encoding` and `hex`. Use `display` for people. Use the hexadecimal bytes (`unix_bytes`) or four-digit code units (`windows_u16`) to recover the exact path on the original platform. Ordinary paths remain strings.

By default, `studio plan` reports only the page and reason for each unresolved conflict. `--include-alignment` requests private source readings. Keep the entire plan private because other fields can include document text.

For a resumable batch, `engine_files_blake3` lists measured files for the readers that ran. PDFium can come from an explicit path. When Careful consults vision, the map includes `vision/server`, `vision/model.gguf` and `vision/projector.gguf`. The values describe the actual bytes selected at startup. The map omits external Tesseract files. An empty map means no measured files were attributed to the result.

When you request OCR in Parse, Librarian checks the manifests for the bundled runtime, detector and recognizer. If any is absent, Standard and Selective can use Tesseract with your configured language. If all three are present but Paddle fails to load, the affected PDF or image reports a failure. Repair or reimport the kit before retrying. The detector needs its verified settings file and valid thresholds. Independent Office files can still finish.

When the batch includes Office files, they can resume independently of OCR and visual model changes. They still require the same executable, rendering options, word output setting, source and intact output pair.

The batch distinguishes an absent optional reader from an invalid installation. It rechecks measured inputs before a worker prepares an image or PDF and before accepting a batch of new or reused results. Precise file identity and change times can avoid repeated hashing. If the reader selection or bytes change, parsing stops. Keep the kit fixed for the run. Restore it or finish installing it, then repeat the command. Earlier published pairs stay in place. These checks compare observations at discrete times.

**Side-by-side benefits.** A provider group can contain a centered cost share and a separate benefit amount. A repeated subheading beside it, printed dividers and independent alignment in several records can support that split. Each word stays in one field. The group label spans both fields. A short emphasized label gets its own row when matching peers, indentation and the baseline of the amounts support that reading.

**Assumptions beside a projection.** A narrow box beside a financial schedule can give unlabeled rates for some of the years. The reader checks the frame, heading and positions of every value against the neighboring periods. When they match, the group title spans the rate columns and years without printed rates stay empty. A panel without that support stays separate. The printed period keeps its own column when a separate caption shares a line with it, the margin repeats on subtotal lines and the periods consistently align beneath their heading. Each subtotal must cross the gap between the caption and the period. Those subtotals keep a single label spanning both columns.

**Pastel highlights on a scan.** If a PDF paints a highlight over scanned text, Studio checks the rendered colour, visible ink and word coverage across that strip. It can attach a mark to OCR words without changing the original, replacing native formatting or rendering the page again.

**Dense newspaper columns.** When a page has four or more narrow columns, a projecting letter can close the gap between them. The reader checks repeated paragraph boxes against the words along both edges of each column. With that support it reads down one column at a time and keeps each word and table intact. A spanning headline or conflicting layout can prevent the split.

**Highlighted code.** A bold keyword inside fixed-width text need not start a new block. In a detected code area, the reader can retain indentation across font changes when the characters share a measured advance and each deeper level follows a visible opening delimiter.

**Conflicting spellings.** For individual image regions the supporting match must come from the same reading of the same region and score at least 0.75. Full-page transcript retries use their own alignment evidence. On a noisy hidden text layer, a local reading and the embedded text can agree at one position and disagree at another. A weak, nearly matching alternative can leave the repeated spelling in place when the two boxes match one to one and no other local fragment crosses that word. The original spelling follows the detected line without gaining an agreement flag. Its alternative remains a conflict and cannot move the line. Numbers and punctuation stay outside this decision.

**Text around a central illustration.** When separate paragraphs wrap around a group of pictures, the reader can finish the text on each side before placing the pictures and their short captions. If a picture sits against an outside margin, or a block cannot be assigned to one side or to the pictures, the normal reading order stays in use.

**Carried column headings.** A sheet can begin with column labels from a previous schedule and then start a different schedule. When both sets have separate underlines and a caption between them, keep the earlier labels in their own table and place the caption before the second table. A word above a tall label needs support from the same column in the earlier heading. Ambiguous groupings retain the original reading.

**Schedule titles.** A bold label below a rule across a schedule can sit inside a cell. The parser can separate it when each indented column has an underlined label, or when two or more ruled sections each contain complete pairs of names and numeric values. It leaves uncertain titles in their original cells.

**Paired schedule totals.** A predicted grid can stop just before a block of printed totals. To extend it, the parser requires a second schedule on the page with the same column labels and matching row names. Each new name and amount must be present below the short grid in the corresponding column. It borrows no text or values from the other schedule.

**Printed asterisks in table cells.** Markdown escapes asterisks in bold and italic text in pipe tables. This keeps a printed footnote mark distinct from an emphasis delimiter. The source text, character spans and HTML tables are unchanged.

**Section regions.** When text and section regions overlap, an isolated bold line wrapping into two or three rows can keep its heading role. Full sentences also need printed underlining. A single bold row of capital letters with a leading bullet can serve as a heading when the selected region labels it as one.

Two adjacent OCR words can agree letter for letter with one word in a scan’s hidden text. In ordinary flowing text, the reader checks the two boxes, the original baseline and the printed gap before removing a space. A visible gap also needs support from the local dictionary. Competing word matches, changes of style and vertical rules keep this check from joining the pair. Inside a single flowing cell, the boxes must also touch and the document must contain the whole word elsewhere. The original words and positions remain available for inspection. Reparse to refresh cached Markdown.

A fitted line can overlap another on a tilted scan. When words at the same horizontal position are vertically separate, the parser can keep the original observations apart. It examines physical gaps before testing for ordinary spaces that happen to align across a paragraph. To reject a table on this basis, the parser needs ordinary spacing across every proposed break. It protects ruled and modelled grids, numeric tables and isolated numbers in data columns. A nearby OCR field label such as “Invoice” or “Case” can keep a bare number out of the printed page index. A plausible label on the same OCR line takes priority over a closer word on another line. Inspect the original where a field meets a footer. The parse cache treats this as a new reading.

On a native PDF, the layout pass keeps large words on a shared baseline together across ordinary spaces. It checks for short side-by-side panels and looks for matching titles over plotted values. A vertical column of amounts on its own gives insufficient evidence for a chart. Narrow spaces can still leave two panels in row order.

On scanned pages, a repeated symbol and aligned titles or a larger opener above a related text block can support a heading. A prominent line left out of the outline can keep its emphasis in styled Markdown. Plain output omits that emphasis. Review headings, dates and amounts against the page before relying on them.

In layout JSON the optional element flag `display` marks a large OCR line reclassified by the heading judge. A missing flag reads as false. The renderer applies Markdown strong emphasis to an eligible unstyled paragraph or list item. It leaves source font weight, word boxes and existing inline spans intact. Rust callers using a literal `Element` must initialize `display`.

On ledgers with vertical rules and a header, the parser can use compact row labels to align alternating amounts across sparse columns. This needs at least four distinct label lines, multiple numeric columns with repeated entries and an aligned value for every label. Check the row, column and amount against the original, especially on wrapped entries and partial grids.

The bundled Paddle reader can check a previously confirmed script on later batches of a scan. It allows up to two unsuccessful script searches per raster during recognition. Mixed scripts, short lines and faint print still need review. When the reader has already recognized a continuous currency amount with two decimal places, the spacing pass can keep a narrow gap at its decimal or grouping separator together. Explicit spaces and wide gaps retain the usual handling. This rule does not correct digits or verify the amount.

Use `librarian parse scans.pdf --ocr=multilingual` to check uncertain readings with local script specialists. Install the bundled Paddle reader, Tesseract on PATH, its `osd` data and at least one supported language pack. The parser uses local files only. It can try up to two language packs on an uncertain upright region, so an additional pass can take several seconds. A script guess requires supporting text, word confidence and page coverage. The check rejects severe over-segmentation and loss of high-confidence ASCII digit sequences of at least three digits. A proposed word with three or more ASCII digits also needs a matching reading at that location. If the original confidently read a single Latin word in that box, Librarian keeps the word. Otherwise an unmatched number disqualifies the alternative reading. A failed page check can still lead to a second reading of individual uncertain words. Mixed languages, short labels and degraded pages still need review. This option is available in Parse and in the terminal form. Use a new output directory whenever the installed engines or packs change.

On pages with two suspect legacy typefaces, multilingual mode can also check each typeface against the printed script. If two different scripts are detected, the reader checks both together. Only unambiguous word positions with strong support across the typeface qualify. This repair skips words containing numbers and keeps the original readings in the layout as excluded evidence. Missing packs or weak evidence can leave garbled text. Check these pages against the original.

On noisy searchable scans, selective and multilingual OCR can verify hidden text with isolated fragments, broken brackets or unexpected capitals within several words. The reader weighs confidence both by character count and by word on well-aligned pages. It keeps ambiguous numeric conflicts for review. When adjacent OCR fragments on one line exactly reproduce a numeric source token inside its original box, the source stays intact and the fragments point back to it. The layout pass checks titles against other panels, numbered sections, list runs and ruled columns before applying author bookmarks.

If a proposed full reading fails the checks, multilingual mode can still check individual words in Indic scripts. An optional second image size must confirm the script and the exact spelling at a unique matching position. This step only considers low-confidence words made entirely of letters and combining marks. It keeps the primary word boxes, confidence and rejected regions. The word receives a `reread` flag. Review these readings against the source, since the same engine can make the same mistake twice.

When local OCR reads a word and a final punctuation mark together, the PDF's hidden layer may place the mark in its own slot. The parser counts it once if the hidden slots spell the exact reading on the same line and their combined box matches it. The original slots still point to the reading in the word map.

The optional script pass uses Tesseract's orientation and script detector on the region after grid removal. A pack must be present in Tesseract's language list. The supported choices are `ara`, `heb`, `ben`, `hin`, `mar`, `kan`, `sin`, `tel`, `tam`, `tha`, `ell`, `rus`, `kor`, `jpn`, `chi_sim` and `chi_tra`. The detector can confuse Sinhala and Kannada. Both readings can compete. The second reader sees the same image, including any errors introduced by preprocessing. A successful reading replaces the OCR proposal for that region before native word reconciliation. Individual script guesses and discarded OCR proposals are not recorded. The detector has a 15 second timeout and each candidate has a 45 second timeout. Tesseract subprocesses use one OpenMP thread. This mode does not enable the table or page-layout models.

The parser retains OCR weight and slant estimates on words. Table cell text omits those estimates. Native font styling, links, underlining, highlights and strikeouts remain available. For searchable scans and pages read entirely by OCR, the parser can recover groups of horizontal rules from the page image if vector rules are absent. It requires a header and repeated gaps between columns on numeric rows.

Selective OCR can read a noisy hidden transcript again on a page with one large image region. Unexpected characters inside words or a high share of isolated fragments can trigger the check, including on sparse scans. The second reading must have sufficient confidence, character coverage and spatial agreement. Exact matches contribute to confidence and reuse their original slots. A numeric source token survives a weak conflicting reading or a proposed merge. The word map links each displaced word to its surviving counterpart. Unmatched source words stay in the text. A rejected reading retains the transcript. Review the source image before relying on disputed text. The bundled OCR reader resets its script preference at each raster. It can reuse that preference within the same raster.

**Routing and style evidence.** The first parse attempt can render a page with 6 to 4,096 words if a raster placement covers at least half the page area, most words belong to a hidden layer and the total area of eligible word boxes is below 1.5 page areas. The image is bounded at 1,800 by 2,400 pixels. The worker skips this additional drawing on retry. Only the style marks and the inferred face are copied from a temporary sample. A bright band behind dark text counts as a possible highlighter mark when the colour clears above and below it. The style pass cannot verify the spelling of the hidden text.

Selective OCR considers a raster placement if it occupies at least 15 percent of the sheet or the page has fewer than 24 non-excluded words containing letters or digits. The existing coverage check handles hidden transcripts. A large region with at least 120 usable visible words spread over 40 or more of 64 equal tiles also counts as covered. Broken-font checks still run. A signature, caption or typed reply can leave most of a scanned form uncovered. Small labels in figures and text behind dense overlays may require standard OCR.

**Tables and headings.** Repeated column labels and a regular numeric axis help resolve parent spans. A compact bold block immediately above a table can supply its header when the words line up with occupied columns. A ruled matrix can qualify through dense cell occupancy. Shared row positions distinguish parallel tables. Painted cell boundaries and an underlined amount column can support table recovery when the first pass finds no table. Heading tests use vertical gaps, neighbouring paragraphs, centered lines and list boundaries. The renderer retains emphasis on figure text and run-in labels. A CJK ordinal split at font changes can rejoin across two close word gaps.

`--ocr=careful` reads the lines that the bundled engine doubts a second time with a local vision model. The recognizer checks each word that the model proposes, and a word it does not support is refused. Text from this reading is marked in the JSON and should be compared with the page where it matters. Section 4.1 of [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md) describes the check. The recognizer keeps words omitted by a proposal. It can decline an entire line when a formula cannot be converted safely. Review names, operators and amounts against the page even after a second reading.

`--structure=careful` runs the structure pass of `--structure=all`, then obtains an advisory table reading from the local vision service. It checks claimed source words and provisional cell assignments against the initial layout. The initial reconstruction always supplies the exported tables. The routing metadata requests whole-page review and records agreement, disagreement or lack of confirmation. A matching table can contain a shared error.

Careful checkpoints include the pinned vision asset hashes and check version. For resumable visual inputs, the key includes the selected server binary digest and, for PDFs, any explicit PDFium library digest. Use a new output directory after changing runtime dependencies. See section 4.3 of the parsing foundation for the exact coverage rules.

**Careful reading.** The two options can be used together or alone and share one model and one server. They need macOS or Linux, the files that `librarian engines install --careful` installs, and the `llama-server` program of [llama.cpp](https://github.com/ggml-org/llama.cpp). That program is not supplied. It is looked for beside this program, then in `/opt/homebrew/bin`, `/usr/local/bin` and `/usr/bin`, unless `--llama-server` names it. It is an error to use either option without the files or the program. The value is written with an equals sign. The server takes about 3 GB of memory while the run lasts. If it stops, it is started again, and the reading in hand is repeated. Table-only careful reading defaults to at most four concurrent files. The two careful modes together default to one file at a time because a long table can hold the shared server beyond a line request's timeout. An explicit `--jobs` overrides these defaults. The Parse form, the graphical interface and the cleaning pipelines do not use careful reading.

`--structure` runs two local models on the image of a page: one marks the regions of the page, the other reads the rows and columns of each table. The words of the result are always the words of the file; a model decides only where they belong. The option needs the files that `librarian engines install --structure` installs, and it is an error to use it without them. `routed` reads the pages on which the parser found a table or an image. The summary and JSON lines hold the count `structure_pages`. The value is written with an equals sign, as in `--structure=all`. Section 4.3 of [PARSING_FOUNDATION.md](PARSING_FOUNDATION.md) describes the models. The Parse form uses them when its box is set. The graphical interface and the cleaning pipelines do not use them.

### 6.2 Cleaning and the queue

| Command | Action |
| --- | --- |
| `clean [SOURCE] [-o FOLDER]` | Queue the source, then process the whole queue with the pipeline each job was queued with. On a terminal, a missing source or destination is chosen in the file browser, and a destination that does not exist is created after a question |
| `run` | Process the queue. Work interrupted earlier is resumed |
| `status` | Print the 1,000 most recent jobs as JSON |
| `status --watch` | Open the terminal interface |
| `tui` | Open the terminal interface. The same as giving no command |
| `gui` | Start a private loopback host in an interactive terminal. Pair a browser or private Portal on that computer. See section 2.3 |
| `pause [ID]` | Pause one job, or every queued and running job |
| `resume [ID]` | Return one job, or every paused, cancelled and failed job, to the queue. A job stopped at a ceiling is returned only if no ceiling stops it: requests used are below the request ceiling; tokens used and held, plus the output allowance of one request, are within the token ceiling; and cost used and held is below the cost ceiling and, after a stop at the cost ceiling, that ceiling has been raised since. Otherwise it is left as it is and listed under `blocked`, with the reason and the `budget` command that raises the ceiling. The size of the next request is not known in advance, so a job returned after a cost raise may stop again |
| `budget ID` | Print as JSON: `explanation`; `state` (the job's `status`, `ceilings`, `used` including held amounts, `next_request_tokens`, `priced`, and `exhausted`, the ceilings that stop it); `amendments`, the record of every change; and `resumed` |
| `budget ID --max-requests N` | Raise a ceiling of that job. Also `--max-generated-tokens N` and `--max-cost DOLLARS`. Naming the new ceiling is the authorization. Several ceilings may be named; they are applied together or not at all. A ceiling can only be raised; the job must not be running; a cost ceiling can be raised only where one exists; the amended configuration must still be valid |
| `retry ID` | Queue a new job from the retained original with the current configuration |
| `cancel [ID]` | Cancel one job, or every queued, running and paused job |
| `prepare SOURCE` | Render page images and run local OCR only, for a file or for each file directly in a folder. No model call, no publication. The job ends as `prepared` |

| Option | Command | Meaning |
| --- | --- | --- |
| `-o`, `--output FOLDER` | `clean` | Destination folder |
| `--recursive` | `clean` | Include files in subfolders |
| `--create-output` | `clean` | Create the destination if it does not exist |
| `--extract-only` | `clean` | Disable copyediting, classification and image requests for these new jobs. A started general worker still processes other queued jobs with their own settings |
| `--transcript` | `clean` | Apply the fast transcript copyedit to untimed speech. Requires fast editing and excludes `--extract-only`. SRT and VTT already identify themselves as speech |
| `--no-vision` | `clean` | No image requests |
| `--body-only` | `clean` | Omit front matter, title, synopsis, page markers and review notes |
| `--queue-only` | `clean` | Queue without starting the worker |
| `--quiet` | `run` | No progress display and no result lines |
| `--start` | `resume`, `retry`, `budget` | Start the worker afterwards and wait for it. For `budget` it implies `--resume`. `resume ID --start` does not start the worker when that job is blocked |
| `--resume` | `budget` | Return the job to the queue after raising its ceiling. Requires a ceiling option. The job is returned only if no ceiling stops it any longer; `resumed` is then 1, otherwise 0 |

`pause` and `cancel` print the number of jobs changed; `resume` prints the number resumed and the jobs left blocked. A job not in a state the command can change is left as it is, and the exit status is 0. `clean`, `run` and `prepare` do not require Setup and are not stopped by an unverified provider; they require a usable configuration and, for model work, a key.

A command that starts the worker prints one line that begins "Notice:" on the error stream when a queued or running job calls a model and the provider of the configuration in use is not ready. The line gives the reason: no provider, key or model is configured; a session key is not present; or the provider has not passed a connection check with its present settings. The command then proceeds. The commands are `clean` without `--queue-only`, `run` without `--quiet`, `prepare`, `resume --start`, `retry --start` and `budget --start`.

Raising a ceiling changes that one job. Its completed work, its cached replies and its counts of requests, tokens and cost are untouched, and the change is recorded with the consumption at the time and the words "from the command line". `resume ID` for a job that a ceiling still stops prints the reason on the error stream and exits with status 1. `resume` without a job number prints the reason for each blocked job and exits with status 0.

Only one worker may process a workspace at a time. Jobs run one at a time in order of job number. A foreground queue worker on a terminal shows a progress line. On an interrupt signal that worker pauses all queued and running jobs, keeps committed work and stops. Ctrl+C at a `gui` terminal stops the browser host. A selected worker started through that host can continue separately.

### 6.3 Inspection

| Command | Output |
| --- | --- |
| `show ID` | The job, its metadata, its page counts and its last 100 events, as JSON |
| `pages ID` | A JSON array with one object per page: image path, size of the native text in bytes, and whether OCR, visual reading and copyedit are done |
| `pages ID --page N` | The contents of page N: image path, native text, OCR, visual reading, copyedit |
| `print ID` | The published Markdown |
| `changes ID` | The editing record of a job of the fast pipeline, as text: the sections edited, the rounds, the commands applied and not applied, the sections not confirmed by a check, the source words, the words in the result, the count of source words in each class of section 9.3, and the words added. Each section follows with its number, the headings above it, its rounds and, when so, "not confirmed"; the notes of the model and the problems of its rounds; and its changes, as words that became others, words removed, and runs of two or more words added. With `--json` the record is printed as JSON. For a job without a record one line says "No editing record is kept for this job. Records are kept by the fast pipeline." |
| `review JOB` | Read the list of findings and OCR coverage. Use `--json` for the full record |
| `passage JOB BLOCK [--find TEXT] [--cell LINE,ROW,COLUMN] [--source-image N \| --cell-image N] [--open-image] [--open-original]` | Accepted Markdown and source evidence for a search hit. `--find` also looks for literal text in contributing excerpts and source cells. The image options use zero-based indexes and report a local image path. `--cell` uses one-based display coordinates. `--cell-image` requires `--find` or `--cell`. `--open-image` opens the selected image in the system viewer. `--open-original` opens the retained original |
| `search QUERY [-l N]` | Passages containing every word of the query. `-l` or `--limit` defaults to 20 and allows up to 1,000 |
| `catalog` | Complete and needs-review jobs with metadata, class and accession number, as JSON |
| `stats` | Documents, requests and tokens by status, and documents by class, as JSON |
| `editorial ID` | The role contract, the reviewed segments with their `review:N` identifiers, the request packets, replies, revisions, interventions and expert feedback of an editorial run, as JSON |
| `prompts` | The role names, versions and SHA-256 hashes |
| `prompts ROLE` | The text of `copyeditor`, `reviewer` or `protocol` (the editorial pipeline), or of `edit`, `check`, `survey` or `brief` (the editor of the fast pipeline, section 9.3). The version name, such as `editor-edit-v2`, is also accepted |

### 6.4 Publication and feedback

| Command | Action |
| --- | --- |
| `export ID -o FOLDER [--format md\|txt\|okf] [--create-output]` | Write a finished edition from the workspace. The default is `md`. Create a missing destination with `--create-output`. Prints the resulting file or bundle directory. With `--json`, prints `job`, `document`, `format` and the absolute `path` |
| `feedback ID --segment review:N --replacement FILE --reason TEXT` | Record an expert correction in the workspace database |

Export reads the accepted blocks of a complete or needs-review job. It runs while workers process other jobs. It creates no job, accession or search entry and makes no model request. Markdown uses the current filename template, front matter, title, synopsis, page markers and review-note settings. Plain text (`txt`, also `text`) reads headings, paragraphs, link labels and image descriptions. It reads each table value with its header bands or column number and identifies blank cells. It omits long runs of leader dots after table labels. For recognized units in a heading or unit band it reads the printed value followed by the unit, retaining scales such as thousand or million. Explicitly linked header notes are read once. A baseline number is identified as a note only when multiple headings agree with the adjacent numbered definitions. Other numeric labels remain part of the header. A linked footnote is read at its first reference. Formulas use the supplied spoken description when available. Common arithmetic, powers, fractions and roots have spoken forms. Other formulas retain their source notation. Markdown (`md`, also `markdown`) and OKF copy referenced workspace images into an adjacent `assets` folder.

An OKF v0.1 bundle is a directory with a `.okf` suffix. Its root `index.md` declares the format version. Classification folders contain indexes leading to the edition's concept. Unclassified editions use the unclassified folder. The concept carries YAML front matter with the source type and filename, title, document URN, edition job number and timestamp. Classification, tags and synopsis are included when available. Relative links work when the bundle is moved. The bundle appears as a complete tree. A matching file or bundle is reused. A conflicting name receives a numbered suffix. A conflict with the contents of a referenced image stops the export.

`feedback` stores the source evidence, the model's text, the corrected text and the reason. It does not change the published file, any prompt or any model.

### 6.5 Configuration and engines

| Command | Action |
| --- | --- |
| `setup` | Go through every Setup step in order. See section 4 |
| `config show` | Print the configuration as TOML |
| `config path` | Print the path of the configuration file |
| `config schema` | Print the JSON Schema of the configuration |
| `config set KEY VALUE` | Set one value. The key has the form `section.field`, or `taxonomy.CODE`, `output.fields.NAME` or `processing.glossary.TERM`. A value that is valid JSON is read as JSON; other text is a string |
| `config edit` | Open the file in the editor named by `VISUAL` or `EDITOR`, then validate it. The file is created if absent. The default editor is `vi`, or `notepad` on Windows |
| `config reset` | Copy an existing file to `config.toml.backup-SECONDS`, then write the defaults |
| `engines install` | Download, verify and install the engines into the workspace, with the OCR models for further scripts. An engine from an earlier release that this release replaces is exchanged |
| `engines install --structure` | The same, with the page structure models for `parse --structure` and `studio reread --mode structure`. They add 282 MB |
| `engines install --careful` | The same, with the vision model that `parse --ocr=careful` and `parse --structure=careful` use. It adds 1.0 GB |
| `engines list` | Print the pinned engine assets for this platform |
| `engines verify` | Check the same folders as `engines install` without opening the library database, loading models or making a network request. Add `--structure` or `--careful` to check those kits. `--json` returns an entry for every selected folder. Exit code 1 means at least one folder needs attention. |
| `doctor` | Print the workspace, configuration path, platform, provider protocol, whether a model and a credential are configured, the pinned engine assets and the office renderer found. It does not check that the engines are installed. No provider request is made |
| `doctor --load-engines` | In addition, load PDFium and the OCR models |

`engines verify` checks the archive identity against this release and reads the installed files listed in each manifest. Current single-file downloads and their side files also have individual release checksums. For extracted archives, file checksums come from the local inventory. Keep the original trusted transport package for independent verification. A file check alone cannot establish that a model loads or produces accurate results. If installation encounters a damaged inventory, keep the affected folder aside before restoring a verified copy.

### 6.6 Direct conversion

| Command | Action |
| --- | --- |
| `convert SOURCE [-o FILE]` | Convert a `.txt`, `.md` or `.markdown` file of at most 16 MiB to normalized Markdown, without the queue. The output file must not exist and its name must end in `.md` |
| `inspect SOURCE` | Print Markdown syntax counts for such a file |

### 6.7 Exit status

| Status | Meaning |
| --- | --- |
| 0 | Success. Also an exit by Ctrl+S, and output written to a closed pipe |
| 1 | An error; a job that failed or stopped at a ceiling; `parse` with a file that failed; `resume ID` for a job that a ceiling still stops |
| 2 | A job that needs review. Also an error in the command line |
| 3 | A job that was paused or cancelled |

Job statuses are returned by `clean`, `run`, `prepare`, `resume --start`, `retry --start` and `budget --start`. The jobs considered are: for `clean` and `prepare`, those queued by the command; for `run`, those queued or running when it started; for `resume --start`, all queued jobs; for `retry --start`, the new job; for `budget --start`, the named job. If any of them failed or stopped at its budget the status is 1. Otherwise it is 2 or 3 according to the last such job in the list.

## 7. Configuration

The configuration file is TOML. Unknown keys are rejected. A missing file yields the defaults. `version` must be 1.

### 7.1 `[provider]`

| Key | Default | Meaning |
| --- | --- | --- |
| `catalog_id` | `openai` | The preset chosen in Setup |
| `kind` | `responses` | Protocol: `responses`, `chat` or `anthropic` |
| `base_url` | `https://api.openai.com/v1` | Endpoint. HTTPS is required except for a local host. It may hold no user name, password or query |
| `structured_output` | `schema` | How structured replies are requested: `schema`, `json` or `prompt` |
| `model` | empty | Model for text |
| `vision_model` | empty | Model for image requests. When empty, `model` is used |
| `temperature` | none | When set, sent as `temperature` with every request to a `chat` or `responses` endpoint. It is not sent to an `anthropic` endpoint. 0 to 2. Setup sets it to 0 for Cerebras and Groq and leaves it unset otherwise, because some reasoning models refuse a temperature (section 4.6) |
| `reasoning_effort` | empty | When not empty, sent with every request: as `reasoning_effort` to a `chat` endpoint and as `reasoning.effort` to a `responses` endpoint. It is not sent to an `anthropic` endpoint. At most 16 lower-case ASCII letters, for example `none`, `low`, `medium` or `high`. The words a model accepts depend on the model. Setup sets the key when a model is chosen (section 4.6) |
| `credential` | none | Reference to the stored key |
| `key_env` | `OPENAI_API_KEY` | Environment variable read when no credential is stored |
| `namespace` | `default` | Separates caches and rate limits of different uses |
| `prompt_cache` | `implicit` | Provider prompt caching: `off`, `implicit`, `explicit` (Responses only) or `ephemeral` (Anthropic only) |
| `cache_ttl_hours` | 168 | Lifetime of locally cached replies. 0 disables reading the cache |
| `timeout_seconds` | 180 | Request timeout, 1 to 3600 |
| `attempts` | 4 | Attempts per request, 1 to 8 |
| `concurrency` | 3 | Requests in flight, 1 to 16. In the fast pipeline, the number of sections surveyed or edited at once |
| `requests_per_minute` | 60 | Ceiling on the request rate, at least 1. See "Pacing" in section 8 |
| `tokens_per_minute` | 120000 | Ceiling on the token rate, at least 1024. See "Pacing" in section 8 |
| `context_tokens` | 32768 | Context budget. At least `max_output_tokens` + `chunk_bytes` + the length of `style` + 4096 |
| `max_output_tokens` | 8192 | Output limit per request, at least 256. A request of the fast pipeline's editor carries a smaller limit of its own (section 9.3) |
| `input_price_per_million`, `cached_input_price_per_million`, `output_price_per_million` | none | Prices for cost accounting |
| `vision_input_price_per_million`, `vision_cached_input_price_per_million`, `vision_output_price_per_million` | none | Prices of a separate vision model |

The defaults of `concurrency`, `requests_per_minute` and `tokens_per_minute` are those of a configuration that Setup has not touched. Choosing a provider preset in Setup sets all three: to 16, 900 and 450000 for Cerebras and Groq, and to 3, 60 and 120000 for every other preset.

### 7.2 `[processing]`

| Key | Default | Meaning |
| --- | --- | --- |
| `pipeline` | `fast` | `fast`, `editorial` or `archival`. See section 9. A configuration file that holds the key keeps its value. A file without the key uses `fast` |
| `edit` | true | Copyedit with the model |
| `classify` | true | Title, synopsis, tags and class from the model |
| `vision` | true | Send images to the model. In the fast pipeline these are pictures and image files; PDF pages are not sent |
| `prepare_only` | false | Page images and OCR only. Read by the editorial pipeline only |
| `ocr` | `paddle` | `paddle` or `tesseract` (local OCR), `vision` (no local OCR; in the fast and archival pipelines the model reads an image file, in the editorial pipeline the same as `off`), or `off`. In the fast pipeline the value also selects the engine that reads the scanned pages of a PDF (section 9.3) |
| `ocr_language` | `en` | Read when Tesseract is used. That is when `ocr` is `tesseract`, and when `parse --ocr` or the fast pipeline reads a scanned PDF page with Tesseract because the bundled engine is not installed. The value is the Tesseract language, or several joined by `+`, for example `eng+deu`. The value must be non-empty and consist of ASCII letters, digits, `_`, `+` and `-`. It must name languages for which Tesseract has data on the computer; this is checked when Tesseract is chosen in Setup, by the engines step of Setup, and when Tesseract is used. A worker reads the list of installed languages once. The whole values `en`, `zh` and `ja` of earlier files are taken as `eng`, `chi_sim` and `jpn` where those are installed. Where Tesseract is not used the key has no effect and every value is accepted. The bundled engine recognizes the scripts named in section 11 without a setting |
| `page_concurrency` | 3 | Pages read at once, 1 to 16. Read by the editorial pipeline only |
| `chunk_bytes` | 6000 | Size of a source window, 512 to 32000. Not used by the editor of the fast pipeline |
| `section_words` | 2500 | Fast pipeline: the largest size of a section, in words, 200 to 40000. A document is cut at its headings first (section 9.3) |
| `edit_rounds` | 3 | Fast pipeline: the number of check rounds after the edit of a section, at most, 0 to 12 |
| `evidence_rounds` | 3 | Evidence requests allowed per passage, 0 to 8. Read by the editorial pipeline only |
| `transcript` | false | Fast copyediting treats untimed sources as speech when enabled. SRT and WebVTT select the speech contract automatically. |
| `house_style` | empty | Editorial preferences. Given on the card of every request of the fast pipeline's editor, and added to the fixed role prompts of the editorial pipeline |
| `style` | built-in | Prompt of the archival pipeline. In the editorial pipeline only a changed value is used, as house style. The fast pipeline does not use it |
| `glossary` | empty | Terms passed to the prompts. The fast pipeline gives them on the card as the owner's terms, and to the merge of the brief |
| `classification_override` | none | A class code that replaces the model's. Editorial pipeline only |
| `office_renderer` | none | Path of the LibreOffice `soffice` executable |
| `render_width` | 2000 | Page image width in pixels, 512 to 4096 |
| `remove_page_furniture` | true | Remove repeated headers and footers from the text of a PDF of three or more pages. Not read by the fast pipeline, in which the parser leaves page furniture out |
| `preserve_original_on_review` | true | Archival pipeline only: keep the source text when an edit raises a finding |
| `max_file_bytes` | 2147483648 | Largest accepted source |
| `max_requests` | 10000 | Requests allowed per job |
| `max_generated_tokens` | 10000000 | Output tokens allowed per job |
| `max_cost` | none | Cost allowed per job. Requires input and output prices, and vision prices when a separate vision model is set |

### 7.3 `[output]`

| Key | Default | Meaning |
| --- | --- | --- |
| `frontmatter` | true | Write a front matter block |
| `title` | true | Write the title as a first-level heading |
| `summary` | true | Write a "Synopsis" paragraph |
| `page_markers` | false | Write an HTML comment at source page boundaries |
| `review_notes` | true | Write a "Review notes" list |
| `filename` | `{class} - {title} - {number}.md` | File name pattern |
| `fields` | identity for eight fields | Front matter key for each of `id`, `title`, `summary`, `tags`, `class_code`, `taxonomy`, `source`, `status`. `sequence` may be added. A field left out is not written. Keys must be unique and consist of ASCII letters, digits, `_` or `-` |

File name placeholders:

| Placeholder | Value |
| --- | --- |
| `{title}` | Title |
| `{class}` | Class code. `unclassified` when there is none, which occurs only in the fast and archival pipelines; the editorial pipeline assigns `000` |
| `{number}` | Job number, six digits |
| `{sequence}` | Accession number within the class, six digits. The job number when there is none |
| `{id}` | First 12 characters of the document identifier |

Any other placeholder is rejected. Characters not allowed in file names are replaced by `_`. Leading and trailing spaces and dots are removed. A name is cut to 180 bytes. An empty name becomes `untitled`. A name reserved by Windows is given a leading `_`. `.md` is added when absent. If a file of that name exists, ` (2)`, ` (3)` and so on is added.

### 7.4 `[taxonomy]`

A table of class code to class name, given to the classification prompt. The default is ten classes, `000` to `900`, in the manner of the Dewey Decimal Classification.

## 8. Providers

These are presets in this build. A listing gives no guarantee of current model availability, price, retention policy or account access. Review the chosen provider and any gateway before sending documents. An authorized AI job can send text and, when enabled, images. Usage and cost records depend on the saved pricing and the provider's usage reports. Use the provider's account records for actual charges. A successful connection check covers the recorded request type and gives no measure of document quality.

| Preset | Endpoint | Protocol |
| --- | --- | --- |
| Anthropic | `https://api.anthropic.com/v1` | anthropic |
| Alibaba Qwen · International | `https://dashscope-intl.aliyuncs.com/compatible-mode/v1` | chat |
| Google Gemini | `https://generativelanguage.googleapis.com/v1beta/openai` | chat |
| OpenAI | `https://api.openai.com/v1` | responses |
| xAI / Grok | `https://api.x.ai/v1` | chat |
| Z.ai / GLM | `https://api.z.ai/api/paas/v4` | chat |
| Moonshot / Kimi | `https://api.moonshot.ai/v1` | chat |
| DeepSeek | `https://api.deepseek.com` | chat |
| MiniMax | `https://api.minimax.io/v1` | chat |
| Mistral | `https://api.mistral.ai/v1` | chat |
| OpenRouter · model gateway | `https://openrouter.ai/api/v1` | chat |
| Together AI | `https://api.together.xyz/v1` | chat |
| Fireworks AI | `https://api.fireworks.ai/inference/v1` | chat |
| Cerebras | `https://api.cerebras.ai/v1` | chat |
| Groq | `https://api.groq.com/openai/v1` | chat |
| NVIDIA NIM | `https://integrate.api.nvidia.com/v1` | chat |
| Hugging Face · inference gateway | `https://router.huggingface.co/v1` | chat |
| Nebius Token Factory | `https://api.tokenfactory.nebius.com/v1` | chat |
| Novita AI | `https://api.novita.ai/openai` | chat |
| SiliconFlow · International | `https://api.siliconflow.com/v1` | chat |
| SambaNova | `https://api.sambanova.ai/v1` | chat |
| Ollama · local | `http://localhost:11434/v1` | chat |
| LM Studio · local | `http://localhost:1234/v1` | chat |
| Custom compatible endpoint | entered by the user | chosen by the user |

Structured replies are requested in `json` mode for Qwen, Z.ai, Moonshot, DeepSeek, MiniMax, Cerebras, Groq, NVIDIA NIM, Novita AI, SiliconFlow and SambaNova, and in `schema` mode for the others. Every reply is also checked locally against the expected schema.

The presets record each provider's published endpoint. The measurements of section 9.9 were made against Cerebras. The Gemini 4 Neon text editor was also exercised with a live key. When chosen in Setup it starts at low reasoning effort, which can be changed in processing defaults. The connection check of section 4.5 verifies the chosen provider, key and model.

**Requests.** A request that receives a 5xx status, or that fails in transport, is tried at most `attempts` times in all, with increasing delay or the delay the provider states. A stated delay longer than `timeout_seconds` fails the request. A request that receives HTTP 429 waits and is sent again for as long as the job runs, and the wait does not use up an attempt. It waits for the time the provider states in `retry-after` or, failing that, in `x-ratelimit-reset-tokens-minute`, `x-ratelimit-reset-requests-minute`, `x-ratelimit-reset-tokens` or `x-ratelimit-reset-requests`; otherwise 2, 4, 8, 16 and then 32 seconds, with up to 2 seconds added. A wait is from 1 to 120 seconds. Pausing or cancelling the job ends the wait. The first wait of a request is recorded by the info event "The provider's rate limit was reached; waiting for it to reset". Each try counts as one request against `max_requests`. Any other HTTP error fails at once. Redirects are not followed. The connection time limit is 20 seconds. A reply may be at most 16 MiB. A request estimated to exceed `context_tokens`, or the whole of `tokens_per_minute`, is not sent. For this estimate the input is counted at one token per byte, and the input of a request of the fast pipeline's editor at one token per three bytes; for an Anthropic endpoint the provider's token-count service is consulted before such a request is refused. In the editorial and archival pipelines, a reply cut off at the output limit causes the source to be divided and the work continued from the source, not from generated text. In the fast pipeline the round is recorded without a reply and the next round is told to send fewer commands (section 9.3). When `reasoning_effort` is set and a request receives HTTP 400, the error message adds that the model may not accept that value.

**Pacing.** Requests are spaced to `requests_per_minute`, and the tokens of the last 60 seconds are held to `tokens_per_minute`. When a response carries the provider's per-minute limits in its headers, the client uses 90 percent of each reported value in place of the configured one, where that is lower. The configured values are never exceeded. The request limit is read from `x-ratelimit-limit-requests-minute` or, when that is absent, `x-ratelimit-limit-requests`. The token limit is read from `x-ratelimit-limit-tokens-minute` or, when that is absent, `x-ratelimit-limit-tokens`. A request is entered at an estimate of its tokens. For a request of the fast pipeline's editor the estimate is one third of the request's size in bytes plus the request's ceiling on generated tokens. When a reply reports its token counts, the estimate is replaced by the billed count.

**Budgets.** Before each try of a request a reservation is recorded against `max_requests`, `max_generated_tokens` and `max_cost`: one request, the output allowance of the request, and, where prices are configured, an estimated cost. The output allowance is `provider.max_output_tokens`, or, for a request of the fast pipeline's editor, that request's own ceiling on generated tokens (section 9.3). A job therefore stops at the token ceiling when less than one request's allowance remains. A request that would exceed a ceiling is not sent, and the job stops with status `budget_exhausted` and a message that names the ceiling. Reservations survive a restart. A reservation is released when the reply reports token counts, on HTTP 429 and on other HTTP errors below 500. It stays held, and counts against the ceiling, for a request that failed in transport, received a 5xx status, was answered without token counts, or was in flight when the job was paused or cancelled. The generated tokens of a reply are those it reports as output. When it also reports a total that exceeds input and output together, as Google's OpenAI-compatible endpoint does for a model's reasoning, the excess is counted as generated tokens as well. Cost is computed only when prices are configured and the provider reports token counts. A stopped job continues when its ceiling is raised (sections 5.3 and 6.2); nothing is reset.

**Caches.** A completed reply is stored in the workspace database under a hash of the request. An identical later request is answered from the store without a provider call. This is separate from the provider's own prompt caching, which is selected by `prompt_cache`.

**Images.** A page image of at most 3 MiB and at most 7,680 pixels on its longer side is sent unchanged. A larger image is converted to JPEG and reduced until it is within 3 MiB. The full page image remains in the workspace.

## 9. Processing

### 9.1 Input formats

| Extensions | Handling |
| --- | --- |
| `pdf` | PDFium. Encrypted files are refused. The reading depends on the pipeline; see below |
| `docx`, `pptx`, `ppt`, `doc`, `odt`, `odp`, `rtf`, `xlsx`, `ods` | Office formats. The handling depends on the pipeline; see below |
| `txt`, `text`, `log` | UTF-8 text |
| `md`, `markdown` | Markdown, at most 64 MiB |
| `csv`, `tsv` | Tables, in batches of records |
| `srt`, `vtt` | One unit per subtitle cue |
| `html`, `htm`, `xhtml` | Headings, paragraphs, lists, tables, images, figures and mathematics, at most 32 MiB |
| `png`, `jpg`, `jpeg`, `bmp`, `webp` | One page image |
| `tif`, `tiff`, `gif` | One page image per frame |

Any other extension is refused when the job runs, and the original is kept. Text must be UTF-8.

HTML tables and tables read directly from DOCX XML can have up to 1,000,000 cell positions each. The limit counts the full width of every row, including merged cells and gaps in shorter rows. Overlapping HTML cells stop the import. Graphical imports keep HTML image captions and alternative text without opening linked image files.

The handling of PDF and office formats follows the setting `processing.pipeline`, including for extraction-only jobs.

| Format | `fast` | `editorial` | `archival` |
| --- | --- | --- | --- |
| `pdf` | Read by the deterministic parser. Scanned pages are read by local OCR when an engine is set and installed. See section 9.3 | Every page is rendered to an image and read. See section 9.4 | The text of each page is taken from PDFium. A page without usable text, or with a complex layout, is rendered to an image |
| `docx` | Read directly from its XML | Converted to PDF by LibreOffice, then handled as PDF | Read directly from its XML |
| The other office formats | Refused | Converted to PDF by LibreOffice, then handled as PDF | Refused |

An office conversion is stopped after ten minutes.

Further limits: an image may be at most 16,000 pixels on a side; a rendered page image is at most twice `render_width` in height; a CSV or TSV record may have at most 1,000 columns and 8 MiB; a subtitle line may be at most 1 MiB and a cue 8 MiB; a part of a DOCX file may be at most 64 MiB; Tesseract is allowed 120 seconds a page, and 180 seconds per raster region read by the position-aware parser.

### 9.2 Engines

| Engine | Version | Use |
| --- | --- | --- |
| PDFium | Chromium build 8066 | PDF text, geometry and page rendering |
| ONNX Runtime | 1.22.0, CPU | Runs OCR, page layout and table models |
| PP-OCRv6 small detector, small recognizer and tiny recognizer | PaddleOCR | Local OCR of Latin scripts, Chinese and Japanese |
| PP-OCRv5 recognizers for Cyrillic, Arabic, Devanagari, Korean, Thai, Tamil, Telugu and Greek | PaddleOCR | Local OCR of these scripts |
| LightOnOCR | 3, 0.8B, GGUF | Reading of doubtful lines for `parse --ocr=careful` and of tables for `parse --structure=careful`. Installed by `engines install --careful` |
| Heron page layout model | docling-layout-heron | Page regions for `parse --structure` and `studio reread --mode structure`. Installed by `engines install --structure` |
| TableFormer table model | V1, accurate | Rows and columns of tables for `parse --structure` and `studio reread --mode structure`. Installed by `engines install --structure` |
| LibreOffice | 26.8.2 | Office documents to PDF. In packages only |
| Tesseract | external | Optional OCR. Not supplied |

Engines are pinned by URL and SHA-256. ONNX Runtime comes from Microsoft's NuGet package `Microsoft.ML.OnnxRuntime` 1.22.0. The packager verifies the 121 MB download and installs the runtime library for the platform, its license and its third-party notices. An ONNX Runtime installed from the archives pinned before 24 November 2026 is accepted. The PP-OCRv5 detector and recognizer of earlier releases are accepted and work without the tiny recognizer and the script models; `engines install` replaces them. The terminal and trusted launch profile look first in the workspace `engines` folder and then beside the program. Other folders opened in the graphical interface use the bundled PDFium and Paddle files. Each engine file is checked against its recorded checksum on load. Engine archives cover the four package targets. Each file may be at most 2 GiB. A download ends with an error when no data arrives for 120 seconds.

Outside a Mac candidate, the terminal and trusted graphical launch profile look for LibreOffice first at `processing.office_renderer`, then in the workspace, beside the program, at usual installation paths and on the search path. If `processing.office_renderer` is set and does not name a file, no other place is tried. LibreOffice runs without a display, with a private profile and with document macros disabled. Other folders opened in the graphical interface cannot invoke Office page rendering. The fast pipeline reads DOCX directly.

### 9.3 The fast pipeline

A new configuration uses this pipeline. It is used when `pipeline` is `fast`. It reads the document locally and holds its text as numbered lines on a pad. It cuts the pad into sections along the document's headings. The model repairs each section by sending edit commands, which the program carries out on the pad; text that no command names is not retyped. Each section is edited once, then checked and repaired until the model confirms it or the rounds run out. Several sections are worked on at a time.

1. When the job first runs, the source is copied to `originals/`.
2. The source is read into blocks.
   - A PDF is read by the deterministic parser described in `PARSING_FOUNDATION.md`. Page furniture is omitted and inline styles are retained. The reading edition embeds local figure images. On a searchable scan, an illustrated page can supply the image if the figure has no separate crop. Ordinary scanned prose keeps its page image in the source record. When only table headers span columns, their labels are combined into a Markdown column heading. Body cells that span rows or columns keep their original HTML representation. The Markdown is split into blocks. PDF pages with qualifying raster regions are rendered for local extraction. The cleaner retains each image crop, including regions with no recognized text.
   - Any other format is read by the extractor named in section 9.1.
   - An image file is read by local OCR. It is read by the model instead when `vision` is on and either the OCR reports uncertainty or `ocr` is `vision`. A picture taken from a document is described by the model when `vision` is on. This is the handling of the archival pipeline.
3. With `edit` off, the plan of the archival pipeline is used and nothing is sent for editing. Otherwise the blocks are laid out on the pad, and the pad is cut into sections.
4. When the document has more than one section, every section is surveyed and the surveys are merged into one brief.
5. Every section is edited and checked. `provider.concurrency` sections are worked on at a time. A finished section is committed at once.
6. If `classify` is set, title, synopsis, tags and class are requested once, from excerpts of the text. `classification_override` is not applied and no accession number is assigned.
7. The Markdown is published and indexed.

**PDF image regions and standalone scans.** The reader handles displayed raster regions in PDFs, including pages that also have selectable text. Fast cleaning of JPEG, PNG, BMP and WebP uses the same local reader. With vision enabled, a standalone image can then receive a model reading when local OCR found no text or a word scored below 0.8, or when vision itself was selected as the reader. A new block from that reading cites the retained source image. It retains the original image bytes and records positions in displayed pixels after applying the source orientation metadata. PDF positions use points from the top left of the displayed page. Source-map assets use `librarian-source-layout-v1` and contain the layout document, per-page words, raster readings, fonts and outline. Table cells retain their row, column, text, geometry and word references. OCR text and ruled tables carry review findings on their affected blocks.

| `processing.ocr` | Engine |
| --- | --- |
| `paddle` | The bundled OCR engine when it is installed, otherwise Tesseract when it is installed |
| `tesseract` | Tesseract |
| `vision`, `off` | None |

Tesseract uses the language `processing.ocr_language` of the job's configuration. Each Tesseract process runs on one thread.

An info event records how many PDF pages had raster regions read and which engine supplied the words. Review findings name the affected page. An unread image remains addressable through its retained crop. The parser reports an error when the document has no publishable content.

**The pad.** Every block becomes one or more numbered lines, in order.

| Block | Lines |
| --- | --- |
| Paragraph | Lines of about 60 words. A line ends after a sentence where one ends within the last third of that length; otherwise after 60 words. The lines after the first continue its paragraph |
| Heading | One heading line with its level |
| List item, quotation line | One line. Its prefix (`- `, `1. `, `> `) is kept apart from its text |
| Markdown text of the parser | Read line by line into headings, list items and paragraphs |
| Subtitle cues | The text of consecutive cues is gathered into one paragraph. Cue numbers and time codes are dropped |
| Table, code, equation, picture mark, other structural Markdown | One locked line. A locked line is shown to the model shortened to 80 characters and cannot be edited. It is published as it was extracted |

Before a line is placed on the pad, soft hyphens, zero-width spaces and byte-order marks are removed; the ligatures ff, fi, fl, ffi and ffl are written as separate letters; no-break spaces, tabs and line breaks become spaces; and a run of spaces becomes one space. A pad that no command changes is published as the extracted text in this state.

The model reads the pad one line to a row: the number of the line, a marker, and the text. The markers are `¶` for a line that begins a paragraph, `+` for a line that continues the paragraph above, `H1` to `H6` for a heading, `•` with the prefix for a list item, and the kind in brackets, such as `[table]`, for a locked line. A deleted line is shown as "(deleted)" with its text, and a line taken into another as "(merged into N)".

**Sections.** The pad is cut into sections of at most `processing.section_words` words. A part larger than that is cut at its highest headings first, then at lower headings. A part with no heading left is cut at paragraph starts into near-equal shares, and inside a paragraph only where the paragraph alone is larger than the limit. A section smaller than half the limit is then joined to its neighbour while the two together stay within the limit. Each section records the headings above it, outermost first. The pad and the sections are stored when the job is planned; a resumed job uses them unchanged.

**The card.** Every request of the editor begins with a card of a few lines. Of the rows after `ROUND`, those with nothing to show are left out, and a survey's card holds no brief.

| Row | Content |
| --- | --- |
| `DOCUMENT` | The file name of the source |
| `SECTION` | The number of the section, the number of sections, and the headings above it |
| `ROUND` | The round and the number of rounds |
| `ABOUT`, `VOICE` | The summary and the voice of the brief |
| `SPELLINGS` | Up to 40 terms of the brief, each with the variants to be corrected |
| `ERRORS` | Up to 12 recurring errors of the brief |
| `OWNER` | The terms of `processing.glossary` |
| `STYLE` | `processing.house_style` |
| `BEFORE`, `AFTER` | The last 40 words of the section before and the first 40 words of the section after, as extracted. They are context and are not edited |

**The brief.** When the document has more than one section, every section is sent with its card and pad to the survey prompt, `provider.concurrency` at a time. The survey prompt asks for a one-sentence summary, the voice, the names and terms whose spelling matters with the damaged forms seen, and at most eight recurring machine errors. The surveys are merged by one request into the brief; the merge prompt asks for a summary of at most two sentences, the voice, at most forty terms and at most twelve errors. If the merge fails, the surveys are combined as they are. An info event records the brief, for example "Surveyed 4 sections: 12 spellings and 3 error patterns in the brief". If no section could be surveyed, a warning event says "No section could be surveyed; editing without a brief", and the sections are edited without one. The brief is stored, so a resumed job does not survey again. A survey may generate at most 1,500 tokens and the merge 3,000.

**Rounds.** A section has at most 1 + `processing.edit_rounds` rounds. Each round is one request.

| Round | Prompt | The request holds |
| --- | --- | --- |
| 1, the edit | `editor-edit-v2` | The card and the pad |
| 2 and later, the checks | `editor-check-v2` | The card and the pad as it now stands. Under "CHANGES SO FAR", one line for each line that differs from its original: the words removed, added or replaced, the count of fillers and repeated words removed, numbers lost or added, a run of six or more words removed, a change of kind or of paragraph, a deletion with the text it had, a line merged into another, a line made by a split, or "punctuation or capitals only"; "none" when nothing differs. Under "LAST ROUND", what went wrong in the round before: why its reply could not be used, and each command that was not carried out, with the reason |

The edit prompt asks the model to repair what the machine damaged (wrong words, punctuation, capitals, sentence and paragraph breaks, and debris such as fillers, stutters, page numbers and running heads), to keep the author's words, voice, meaning and spelling, including old or regional forms, and not to summarize, shorten, reorder or invent. The check prompt asks it to undo or correct wrong changes, to repair what is still damaged, and to send again any command that was not carried out. A reply is a JSON object: `ops`, the list of commands; `done`, true when the model finds the section finished; and `note`, one short line. The ceiling on generated tokens of an edit or check is twice the words of the section plus 1,024, and never above `provider.max_output_tokens`. Structured replies are requested as in section 8. When `structured_output` is `schema`, every field of a command is required; otherwise only `op` and `line`.

A section is settled after a round when the reply could be used, every command was carried out, and either the model set `done` or the round changed nothing. An edit that changed anything is always followed by at least one check. A section that is settled is confirmed. A section whose rounds run out first is finished unconfirmed and receives the finding "The check rounds did not confirm section N after R rounds; read it". With `edit_rounds` 0, a section that the edit changed is finished unconfirmed. A finding makes the job end as `needs_review`. A section with no line that holds a letter or a digit outside locked lines is not sent.

A reply that does not match the reply schema, that is not JSON, or that the provider reports as cut off at the output limit, is not used. The round is recorded with the reason, and the next round is told it. A cut-off reply is reported as "the reply was cut off at the output limit. Send fewer commands, the most important first; the rest can follow in the next round". The round counts towards the limit. Any other provider error ends the job as described in section 8.

**Commands.**

| Command | Fields | Effect |
| --- | --- | --- |
| `set` | `line`, `text`; `to` | The line's text becomes `text`. With `to`, the lines after it up to line `to` are marked as merged into it, and `text` stands for all of them |
| `replace` | `line`, `find`, `text` | The one occurrence of `find` in the line is replaced by `text` |
| `delete` | `line` | The line is deleted |
| `restore` | `line` | The line is put back as it was on the original pad: its text, its kind and its paragraph |
| `split` | `line`, `find` | A new paragraph line begins at `find`, with the next free line number |
| `break` | `line` | The line begins a new paragraph |
| `join` | `line` | The line continues the paragraph above |
| `heading` | `line`, `level` | The line becomes a heading of that level, or plain text with level 0 |

The commands of a reply are carried out in order. Nothing is refused for what it changes. A command is not carried out, and changes nothing, in these cases; the reason, which quotes the line as it now reads where that helps, goes to the next round.

| Case | Reason given |
| --- | --- |
| The line is not in the section, or does not exist | "line N is not in this section", "line N does not exist" |
| The line is locked | "line N is locked and cannot be edited" |
| The line is deleted and the command is not `restore` or `delete` | "line N is deleted; restore it first" |
| `find` of `replace` is empty and `text` is empty | "replace needs the exact text to find" |
| `find` of `replace` is not in the line | `"FIND" is not in line N, which now reads: "TEXT"` |
| `find` of `replace` occurs more than once | `"FIND" occurs N times in line N; quote more of it. The line reads: "TEXT"` |
| `set` without text | "set needs the new text; use delete to remove a line" |
| `to` of `set` is not a later line, or the range reaches a locked line or a line of another section | "line N does not follow line N on the pad", "the range reaches line N, which cannot be edited" |
| `split` without text of the line at which to cut | "split needs text from inside line N at which the new paragraph begins" |
| `restore` of a line made by a split | "line N was made by a split and has no original" |
| Any other command | `unknown command "NAME"` |

The program also reads each command for its evident intent.

- A line number, or the line's marker, copied at the start of `text` is removed.
- A `replace` with an empty `find` and a `text` is a `set`.
- A `replace` whose `find` is no longer in the line, but whose `text` already is, is counted as carried out and changes nothing. An earlier round made the repair.
- A `delete` of a deleted line is counted as carried out.
- A `replace` whose `text` already holds the words on one side of `find` replaces the line through to that side, so that those words do not stand twice. The words are taken to be held when the last (or first) three words agree, or when there are three or more of them and at least 70 percent of them appear in `text` in the same order.
- When a `set` or `replace` makes a line of 90 words or more, the lines after it whose last three words it now ends with are marked as merged into it, up to as many words as the line holds.
- After the commands of a round, where a text line now ends with six or more words with which the next text line begins, nine words in ten agreeing in order, those words are removed from the next line. A line left without a letter or a digit is marked as merged. An overlap that the original lines already had is left alone.

**Records.** After every round the state of the section is stored in the table `editor_sections` of the workspace database: its lines, the commands of every round with what became of each, the notes and the problems. A stopped job resumes each unfinished section at its next round. When a section is finished, its text is committed together with its record in the table `clean_ledger`: the rounds, whether it was confirmed, the commands carried out and not carried out, the notes, and the account below. When editing ends, an info event records the totals and the elapsed time. It reads "Edited N sections in S s: N commands applied, N not applied, N rounds in all; N confirmed by a check. Of N source words, N kept, N repaired, N removed as debris or filler, N otherwise removed; N added." The record is printed by `librarian changes ID` (section 6.3) and shown from the document menu (section 5.2).

**The account.** The original text of a section and its result are aligned word by word. A word is a run of letters and digits. Words are compared without regard to case. An apostrophe inside a word is ignored. Digit groups joined by a comma or a point are one number. Every source word is placed in exactly one class.

| Class | A source word that |
| --- | --- |
| Kept | Stands in the result |
| Spelling repaired | Was replaced by a similar spelling. Two spellings are similar when the edit distance between them is at most two fifths of the length of the longer |
| Split or joined, repaired | Was replaced by the same letters divided differently into words |
| Replaced | Was replaced by a different word |
| Filler or stutter removed | Was removed and is "um", "uh", "er", "erm", "ah", "hmm", "mm", "uhh" or "umm"; is part of "you know", "I mean", "sort of" or "kind of"; is "like", "so", "right", "well", "okay", "ok", "actually" or "basically"; or stands beside the same word in the source |
| Repeated run removed | Was removed in a run of three or more words that stands elsewhere in the result |
| Other removed | Was removed for no reason above |

Words added by the result are counted. At most 60 changed places are recorded for a section. When the differing stretches of a section are too large to align (the product of their lengths in words is above 16,000,000), the section is accounted line by line and no places are recorded.

The account decides nothing. It is shown to the check rounds, line by line, and to the reader. It does not establish that the meaning of a section was preserved. That requires a human reader.

**Prompts.** The fast editor surveys and briefs with version 1. Its general copyedit uses `editor-edit-v1` and `editor-check-v1`. Subtitle files (SRT and WebVTT) automatically use the speech copyedit. For untimed speech, use `clean --transcript` or enable **Treat untimed text as transcribed speech** under Processing defaults. The speech instructions permit joining adjacent false starts while retaining purposeful repetition, qualifications and changes of mind. Each job saves its chosen contract with its pad. Earlier pads continue using the general instructions. Use `prompts edit` and `prompts check` for the general contract or `prompts transcript-edit` and `prompts transcript-check` for speech. The command accepts versioned prompt names too. `processing.style` and `processing.chunk_bytes` are not used. If the provider cuts off a reply at the short-section allowance, the worker retries with the configured output ceiling and uses that ceiling for the rest of the run. Each attempt uses the normal request and spending limits.

### 9.4 The editorial pipeline

It is used when `pipeline` is `editorial` and at least one of `edit`, `vision` or `prepare_only` is set.

1. When the job first runs, the source is copied to `originals/`. A file changed between queueing and that moment is read as changed.
2. Pages are prepared. A PDF page is rendered to an image. An office document is first converted to PDF. Text that has no page image is printed to page images in the bundled Noto Sans font, and every byte of the text is checked to belong to exactly one page.
3. Local OCR is run on each page image. A failed OCR is recorded and does not stop the job.
4. If `classify` is set, a first title, synopsis and class are requested from the first page.
5. Three roles then work at the same time.
   - The **Copyeditor** edits the native text of each page. It is skipped when `edit` is off or the page has no native text.
   - The **visual reader** reads each page image together with its OCR. With `vision` off, the native text or the OCR text stands in for the reading.
   - The **Typesetter** merges the copyedit and the reading of each page, in page order, into one Markdown text, and carries an unfinished paragraph to the next page.
6. The **Reviewer** reads the assembled passages in order. It may revise an earlier passage; such a revision must quote the text to be replaced, give its current hash, cite evidence and state a reason. No other role may revise an earlier passage.

   Each of the three roles may ask for source text or an earlier passage, and the Typesetter and the Reviewer for one page image, up to `evidence_rounds` times for each unit of work.
7. Final title, synopsis, tags and class are requested. `classification_override` is applied. An accession number is assigned within the class.
8. The Markdown is published and indexed.

The Copyeditor and Reviewer prompts are fixed texts, `copyeditor-v2.txt` and `reviewer-v2.txt`. They are in the `prompts` folder of a package and in `crates/librarian-core/prompts/` of the repository. Their versions and hashes are recorded with each run. A run cannot be resumed by a build whose role prompts or protocol differ from those recorded for the run; it must be retried as a new job. A change of house style applies to new jobs only. A job begun under the earlier `editorial-v1` runner resumes with that runner's roles.

Code, mathematics, tables, HTML, link destinations, reference definitions, front matter and recognizable literals (addresses, paths, variables, option names, identifiers, version numbers) are replaced by markers before a text is sent for editing and are restored afterwards. A reply that loses or duplicates a marker is rejected.

The model must list every assigned unit of source text exactly once, as represented, merged or unresolved, with a reason, before a passage is accepted. This accounting detects a unit that was skipped or processed twice. It does not prove that the meaning was preserved. That requires a human reader.

A job of this pipeline is published with status `complete`. Unresolved findings of the model are written to `editorial-report.json` and are not placed in the published file.

### 9.5 The archival pipeline

This pipeline is kept so that older jobs can resume. It is also the path taken when `pipeline` is `editorial` and `edit`, `vision` and `prepare_only` are all off, as with `clean --extract-only`. A job whose stored configuration names no pipeline uses it.

It extracts blocks, interprets page images by OCR and, where OCR is uncertain, by the model, copyedits blocks in batches, classifies the document against the taxonomy, and publishes. An edit that changes numbers or quotations, changes the length greatly, or alters protected content raises a finding. With `preserve_original_on_review` the source text of that block is kept. A document with any finding is published with status `needs_review`. This pipeline does not apply `classification_override` and does not assign accession numbers.

### 9.6 Job states

| Status | Meaning |
| --- | --- |
| `queued` | Waiting for the worker |
| `running` | Being processed |
| `paused` | Stopped at a checkpoint by request |
| `cancelled` | Stopped by request. May be resumed |
| `failed` | Stopped by an error. The message is kept with the job |
| `budget_exhausted` | Stopped at a request, token or cost ceiling. Continues from its checkpoint once the ceiling is raised |
| `prepared` | Page images and OCR are done. Nothing was published |
| `complete` | Published |
| `needs_review` | Published with findings |

While a job runs, its stage is shown beside its status.

| Stage | Pipeline |
| --- | --- |
| `recovering` | Any. A job returned to the queue after an interruption |
| `snapshotting`, `extracting`, `extracting and rendering PDF`, `laying out office pages` | Any |
| `preparing page images + OCR`, `quick look`, `reading pages + copyediting`, `assembling`, `reviewing with evidence`, `cataloging` | Editorial |
| `interpreting`, `classifying` | Fast and archival |
| `surveying`, `editing`, `checking` | Fast. Counted in sections: surveyed; edited once; finished |
| `cleaning` | Archival. The fast pipeline records it for a moment before its editor starts |
| `exporting` | Any |

When a general worker acquires the workspace lock, it returns interrupted jobs marked `running` to the queue. A graphical worker recovers only jobs in its reviewed selection. Work is recorded page by page, passage by passage and, in the fast pipeline, round by round. Resume uses those checkpoints.

### 9.7 Published files

A published file has, in this order and each subject to its setting: a front matter block; the title; a synopsis; the body; a list of review notes. Images referred to by the body are copied to an `assets` folder in the destination. The writer stages bytes in the destination directory. On filesystems with exclusive publication it installs the complete file in one operation. On volumes such as exFAT it reserves a new file exclusively, copies and syncs it. A disconnected drive can leave an incomplete copy. The writer verifies retained originals by digest before reusing them. Conflicting user files keep their bytes.

#### Review notes

Library publication checks each distinct referenced image and installs images before the document. On macOS it stages up to 16 images at once on the destination volume. It syncs each temporary file and requests a drive flush before installing a batch. Publication preserves conflicting files. A stopped export may leave unreferenced images. On retry, identical images can be reused. If a file is incomplete or differs, use another output folder or preserve and move that file aside. A hard stop can leave hidden temporary files starting with `.librarian-image-` or `.librarian-document-`. The next run leaves those private files alone. After installing the last batch, the writer rechecks the linked files. Keep the output folder private while exporting. Changes to the folder and its files can still race publication. Repeating an OKF export compares the existing bundle with the edition and its images before making another set of image copies.

Markdown and OKF export copy only figures and linked images retained for that edition. The writer resolves references across the assembled Markdown. A source Markdown file with image URLs under `assets/` keeps those URLs and gets a review note on new import. Supply the linked files separately. A matching filename in another job does not authorize a copy. The writer also checks image evidence kept for passages that could not be resolved. When importing a saved web page, keep the supporting pictures beside the page or in a companion folder outside any Librarian workspace.

Use `librarian review JOB` for a finished library job. In the terminal, choose **Review notes** on the document menu or result screen for a job marked **Needs review**. The list puts specific findings first. General OCR reminders share one line per reading method. A block can contain both kinds of OCR or have additional findings. Only blocks without a specific finding count toward the general-only total. The list leaves the job status and saved findings intact. `clean --body-only` and `output.review_notes = false` omit the list from Markdown. Both keep the record in the library.

`librarian --json review JOB` returns `librarian-review-v1` with block counts, a summary and ordered entries for flagged blocks. Each entry has a one-based `number` for the list, the zero-based `block` for `librarian passage JOB BLOCK`, source `pages` when known and every original message with its category. A finding has a page only when the stored layout confirms that specific notice. For other messages, consult the entry’s pages and the original wording. The CLI opens the database read-only. This command is separate from `studio review`.

The library reads saved paragraphs in Word content controls in order. It uses stored field results and skips field instructions, deleted text and move sources within those controls. It does not update fields or reproduce the original layout. The review list groups matching consecutive content-control notices. Reimport the original to use the revised Word reader.

### 9.8 Search

#### Search and verification

| Operation | Question answered |
| --- | --- |
| Search | Which published title or passage contains the requested terms? SQLite FTS5 uses Unicode word tokens and ignores many accent differences. An unquoted query requires all its whitespace-separated terms in one entry, in any order. Enclose the entire query in straight double quotes for a token phrase. Each entry includes the edition title, so a title can account for a hit. Punctuation such as a decimal point can split a token |
| Reading highlight | Where does this consecutive sequence occur in the displayed text? It can cross emphasis and line breaks. The reader marks the matching characters. An index candidate need not have a literal highlight |
| Source check | Did the contributing excerpt contain that literal sequence? Formatting-only correspondence is reported separately. An edit can produce words missing from every excerpt. In that case examine the contributors |
| Cell position | Which original cells supplied this displayed position? This lookup uses the recorded projection or a verified replay, even for a blank or repeated value |

An empty search returns nothing. New entries and queries expand the common Latin typographic ligatures and remove soft hyphens. A query containing those characters also tries its original spelling. Existing library entries are not automatically rewritten. An older index can miss a new spelling, particularly a plain query for a ligature stored in an earlier edition.

Reader and source comparisons lower case, decompose Unicode canonically, treat the two lower-case Greek sigmas alike, retain accents, expand the seven presentation ligatures from ﬀ through ﬆ, ignore soft hyphens and collapse whitespace. Curly single and double quotes correspond to their straight forms. A hyphen or nonbreaking hyphen (U+2010 or U+2011) corresponds to a hyphen-minus. An ordinary printed hyphen remains meaningful. Letters, numbers and combining marks belong to words. Punctuation normally separates words. A period, comma, Arabic decimal separator or Arabic thousands separator between two numbers keeps the digits together.

| Query | Literal hits | Excluded |
| --- | --- | --- |
| `17` | `17`, `-17`, `17%`, `$17`, `17/48` | `217`, `170`, `17.0`, `17.50`, `117.50`, `0.17`, `1,700`, `17a`, `A17` |
| `17.50` | `17.50`, `$17.50` | `117.50`, `17.500` |
| `café` | `CAFÉ`, including a decomposed acute accent | `cafe` |
| `office costs` | `oﬃce costs`, or the same words on successive lines | `office-costs` |

Signs, currency symbols, percentages and fractions remain part of the surrounding text. This comparison makes no claim about numerical equality, units or currency conversion.

Search JSON is an array. Each hit identifies its schema (`librarian-search-hit-v1`), job, zero-based block, title and snippet. The job and block address one edition in the current workspace, including when a later run publishes a different edition of the same document.

`passage JOB BLOCK --json` returns `schema: "librarian-passage-v1"`, the job and block, document ID, format, title, edition path, retained original path and BLAKE3 digest, and the accepted block as Markdown. Its `sources` array contains the extracted blocks that contributed to the passage. A source block can span a section boundary. For a fast-edited section, `pad_lines` identifies the inclusive original editor line IDs of each contributing block. `edition_bytes` gives its half-open UTF-8 ranges in the accepted Markdown. A split or merged line can share sources. A source deleted from the edition has no accepted range. A job made before the fast editor saved these links can have an empty array. The retained original is still identified. Before opening a retained original, Librarian checks its BLAKE3 digest. If the recorded copy is damaged, re-importing the intact source keeps the damaged file and supplies a verified replacement for earlier editions. Passage lookup, image crops, resume and retry fail when the workspace has no intact copy with the recorded digest.

Each source has an observation name and, when known, its zero-based observation ordinal, an excerpt, and the half-open UTF-8 byte range `start..end` in the text identified by `byte_basis`. The basis can be observation text, normalized subtitle body or label, OCR text, or unavailable. `original_bytes` gives a half-open range in the retained file when recorded for text or Markdown. A subtitle cue gives its printed start and end times. Page numbers start at one. Zero means there is no recorded page. Parser evidence can include an element ID, role, origin, confidence, source image and layout asset. Region rectangles have a top-left origin. PDF coordinates are points, and standalone image coordinates are source pixels.

`--find TEXT` lists literal excerpt matches (`matching_sources`), contributing blocks behind matching edited lines (`edition_sources`) and matching table cells (`matching_cells`). A repeated value can have several matches. Each result uses the job and block of this edition. A new job can produce different blocks and cell positions for the same file.

`--cell LINE,ROW,COLUMN` identifies the first line of the table in the accepted Markdown block, the displayed row and the entry within that row. All three start at one. Count a displayed header as a row. Skip the Markdown separator line and positions covered by an earlier merged cell. For example, `--cell 1,2,3` chooses the third entry on the first body row below a single header in a table that starts the block. Use `--find` as well for possible matches when positional evidence is insufficient.

`cell_resolution` can be `exact`, `combined`, `candidates` or `unavailable`. Exact means the displayed position was verified. It does not certify OCR accuracy. Combined retains several known originals. Candidates match the search text. The reader cannot choose between them for you. Reordering, splitting or rewriting an entry can break the positional correspondence. A simple older rectangular table with a single source can be checked by replaying it in full. More complex older tables can require manual comparison. In new delimited tables, an explicitly empty field differs from padding beyond a short record. The padding has no original cell.

Cell records identify the original element, page, zero-based row and column, spans and any recorded region and unit. A text table can identify an observation and record instead.

The optional `display` object gives the zero-based `line`, `row` and `column` in this edition. Add one to each for `--cell`. The positions in the text view also start at one.

- An exact or combined result includes the requested position. Several originals can contribute to one entry.
- A text match in a PDF or image table includes a display position only when one location is verified. The unchanged table must start at a unique recorded line boundary. With no recorded ranges, it must fill the block. The retained map must place that source cell once. An older single rectangular table can qualify by exact reconstruction. A repeated heading projected into multiple columns has no unique placement.
- Text matches from CSV and HTML observations have no image or display position. A direct lookup of a verified position still reports it.

`--source-image N` and `--cell-image N` index their respective arrays from zero. For a verified cell with a rectangle, add `--cell-image 0` to request the first crop. Local PDF crops require PDFium. A passage source may have a page image or retained image instead of a region. The result's `image_path` locates the image. Missing or altered table assets are reported in `source_warnings`.

The graphical reader binds each request to the open library, edition block and its revision. An image request also carries a digest of the selected evidence and the original file digest. The reader rejects a stale choice. A library keeps at most one verified layout projection for reuse, with a 12 MiB retention budget. File checks use the same rules as the layout inspector. The saved original remains separately verified.

### 9.9 Measurements of the fast pipeline

See the [December 2026 parser comparison](PARSER_COMPARISON.md) for local timings, scores, coverage and known omissions.

Use the [archived comparison guide](../tools/bench/comparison/README.md) to run `dp_pair.py` against published Nutrient Markdown or `trial_parsebench.py` against Nutrient DWS Agentic on three ParseBench v1 tasks. Stage the public inputs separately. Only aggregate holdout results are for reporting.

The figures below were taken on 2026-12-11 against Cerebras, with the editor of section 9.3. Each is the result of one run. The runs used synthetic damage of public-domain text. No run was made on the owner's documents.

**Method.** The script `tools/bench/clean_corpus.py` builds documents from the public-domain reference passages in `examples/editorial_holdout_v*.json`, grouped by category. Cases at odd positions form the development half and cases at even positions the holdout half. Each half has five documents of 649 to 1,074 words. Each document is damaged in three ways, with a fixed seed.

| Damage | Content |
| --- | --- |
| Speech transcript | No capitals and no punctuation; fillers, stutters, false starts and sound-alike words |
| Subtitle file | The same transcript, cut into numbered and timed cues |
| Scanner output | Look-alike characters, split and joined words, hard line breaks with hyphens, stray marks and running heads |

The damaged files are cleaned with `librarian clean DIR -o RESULTS --body-only` and scored with `tools/bench/clean_score.py`. The truth is written to the subfolder `truth` of that folder, which `clean` does not enter; the scoring script reads it there. Word error is the word-level edit distance to the truth, divided by the length of the truth, after lower-casing and removal of punctuation. The settings were the fast pipeline with the defaults `section_words` 2500 and `edit_rounds` 3, `classify` and `vision` off, and the Cerebras preset (`concurrency` 16, `temperature` 0). The scripts need Python with the packages in `tools/bench/requirements.txt`. The scripts and the examples are in the repository and are not part of a package.

**Word error, before and after cleaning.**

| Model, reasoning effort | Half | Speech transcript | Subtitle file | Scanner output |
| --- | --- | --- | --- | --- |
| `qwen-3.8-27b`, `none` | Development | 0.121 → 0.019 | 1.361 → 0.020 | 0.059 → 0.001 |
| `qwen-3.8-27b`, `none` | Holdout | 0.119 → 0.021 | 1.360 → 0.021 | 0.064 → 0.004 |
| `qwen-3.8-27b`, `low` | Development | 0.121 → 0.121 | 1.361 → 0.121 | 0.059 → 0.048 |
| `gpt-oss-120b`, `low` | Development | 0.121 → 0.150 | 1.361 → 0.199 | 0.059 → 0.065 |

In each half one document, a subtitle file, ended as `needs_review` because its one section was not confirmed by a check. The rows for reasoning `low` and for `gpt-oss-120b` were taken the same day during the development of the editor, before its last changes. The word error of an uncleaned subtitle file is above 1 because its cue numbers and time codes count as extra words. The pipeline that the editor replaced, which sent each passage in one request and refused replies by word counts, gave 0.023, 0.033 and 0.002 on the development half and 0.032, 0.027 and 0.002 on the holdout half on 2026-11-19 with `qwen-3.8-27b`. The editor is better on speech and subtitles in both halves, and worse on the scanner output of the holdout half. With `gpt-oss-120b` the editor made the text worse than it was. The script also records a score that keeps capitals and punctuation. The truth uses nineteenth-century punctuation, so that score is not a measure of correctness and is not given here.

**Choosing the editing instructions.** Applying the speech contract to every file increased word error on held-out scanner text from 0.004 to 0.014. General inputs therefore use the established copyedit, which already repairs stutters and damaged sentences. Timed subtitles and an explicit transcript request use the speech instructions. This choice depends on the input type or the reader’s instruction. File names and benchmark answers play no role.

**Direct comparison.** A short transcript based on the USDA honey report was given to Gemini CLI and to Librarian with the same publication instructions, model (`gemini-4-neon`) and low reasoning setting. Both preserved the production figures, the qualification about multi-state colonies and the speaker’s purposeful repetition. Both put sentence punctuation inside a quoted field label. The direct CLI finished in 18 seconds with one request. Librarian’s explicit transcript run finished in 27 seconds and recorded the source, applied edits, a separate check and the accepted edition. In an earlier default-reasoning trial the model spent the small section allowance before producing usable commands. The worker now accounts for a truncated attempt and can retry within the configured output ceiling. These single-document timings do not predict throughput or cost.

In a separate two-section run the shared brief connected the transcription “Aveline Queenby” to “Aveline Quenby” introduced earlier. The worker stopped at its authorized five-request limit after saving the repairs. A fresh process reused the brief, the finished first section and the edits in the second. One additional check published the edition. Comparison to source showed exactly two changes, the name correction and one removed duplicated phrase.

**Longer documents.** Two longer documents were made outside the repository from the same reference passages and damaged in the same way: a speech transcript of 21,670 words of truth, and a scanner output in Markdown with chapter headings, of 8,688 words of truth. They were cleaned with `qwen-3.8-27b` and the settings above.

| Document | Word error | Editing time | Requests | Input tokens | Output tokens | Outcome |
| --- | --- | --- | --- | --- | --- | --- |
| Speech transcript, 10 sections, 35 rounds | 0.121 → 0.019 | 125 s | 46 | 226,826 | 69,007 | `needs_review`: 3 sections not confirmed by a check |
| Scanner output | 0.059 → 0.001 | 6.5 s | 14 | 61,094 | 25,368 | `complete` |

The editing time of the speech transcript was held by the account's limit of 150,000 tokens per minute for that model, as the provider reported it in its response headers.

**Time.** The 15 documents of the development half took 44 s with 36 requests, and those of the holdout half 33 s with 41 requests, one document at a time, with queueing and publication.

**Recorded rounds.** The rounds of a run are kept in the table `editor_sections`. The example program `crates/librarian-core/examples/replay.rs` applies recorded rounds again with the harness as it is built, without a model, and prints the result (section 12). Applied to the recorded rounds of the speech transcript above, a change to how commands are carried out lowered its word error from 0.029 to 0.019 at no cost.

**A scanned PDF.** On 2026-11-19, with the pipeline then in use, a two-page PDF of page images only, holding 811 words, was cleaned with `qwen-3.8-27b`. Its pages were read by Tesseract. The job completed in 4.9 s. The bundled OCR engine was not run on this path, because its models could not be downloaded in the development container. That run predates raster-region OCR.

## 10. The WebAssembly package

The crate `librarian-wasm` exports one function, `execute_json`. It gives access to the document model, the editorial prompts and reply schema, literal protection and restoration, revision checks, text planning and file naming. It performs no file access, OCR or provider request. It is built for Node and for the web by the workflow. No program in this repository uses it.

## 11. Limits and known conditions

- **Credential stores.** Storing a key in Keychain, Credential Manager or Secret Service has not been exercised by the automated tests, which use a stand-in store to test the order of operations, the rollback and the recovery. On a computer with no credential store the key can be kept for the session only.
- **Session keys.** A session key is not available after the program exits. Home then shows "the session key has not been entered in this session". When work that calls a model is queued or started, the terminal interface asks for the key again (section 5.1), without a request; until it is entered, work that calls a model is not queued from the import form and the queue is not started from the terminal interface. The commands do not ask for it.
- **Where the provider is checked.** In the terminal interface the provider is checked when work is queued from the import form, when **r** runs a finished document again, and whenever the worker is started. The check is of the configuration in force. A job keeps the configuration it was queued with, so a job queued under another provider is not covered by it. The commands `clean`, `run`, `prepare`, `resume --start`, `retry --start` and `budget --start` are not stopped by the check; they print a notice (section 6.2). A job whose provider or key is missing fails when it first calls the model, with a message that says so.
- **OCR models.** The bundled OCR models read Latin scripts, Chinese, Japanese, Cyrillic, Arabic, Devanagari, Korean, Thai, Tamil, Telugu and Greek. Other scripts need Tesseract or the model's own reading of the page. A page that mixes two of the further scripts is read with one of them.
- **Engines from the command line.** The commands install no engine by themselves; `librarian engines install` does.
- **Print layout.** Text printed to page images is set in one font without complex-script shaping. The native text is kept separately and is not affected.
- **Scanned PDFs.** `parse` reads scanned pages only with `--ocr` or the box of the Parse form, and the fast pipeline only when `processing.ocr` is `paddle` or `tesseract`. Both need a local OCR engine to be installed. Otherwise such pages are reported and not read. The reading by Tesseract was run by the developers on one two-page document. The reading by the bundled engine on this path was not run, because its models could not be downloaded in the development container.
- **The fast pipeline.** No model reads a PDF page in this pipeline. PDF illustrations are published as local images with their printed labels when available. A captioned screenshot that OCR reads as a grid can appear as one local image with selectable printed callouts. The source layout retains the measured cells. For a scanned manual that needs descriptions of its diagrams, choose the editorial pipeline and enable image reading. Of the office formats only `docx` is read. A section that the check rounds do not confirm is published as the last round left it, with a finding. The account of section 9.3 counts words and does not establish that meaning was preserved. The editor was measured with `qwen-3.8-27b` only; with `gpt-oss-120b` it made the text worse (section 9.9).
- **Quality.** A status of `complete` records that the pipeline ran to its end. It is not a statement that the document is correct. The paid field runs in section 9.9 used public-domain material and a short dictated-style example with authorized provider accounts. They establish results on those particular inputs. The two personal-document runs on record used an earlier version.
- **Platforms.** The terminal workflow targets the four systems in section 2.1. The browser host is part of the Rust executable. The standalone graphical package requires macOS 13 or later. The graphical workflow has been exercised on a Mac with local PDF processing and Markdown export. This gives no result for other operating systems, every browser or Portal version, every engine or live provider work on personal documents.

## 12. Building and checking

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
cargo build --release --locked -p librarian-cli --target aarch64-apple-darwin
python3 tools/package.py aarch64-apple-darwin --check-engines
```

`tools/package.py` assembles a package from a built program. It downloads the pinned engines and LibreOffice, verifies their checksums, and copies the licenses. With `--check-engines` it loads PDFium and the OCR models through `doctor --load-engines`, then converts a two-page DOCX and a two-slide PPTX with `prepare` and checks the page order, the text and the OCR.

The package is written to `dist/` as `librarian-TARGET.tar.gz`, or `.zip` on Windows, with a `.sha256` file. The options `--binary` and `--output` name another program and another folder; `--fetch-common` only downloads and verifies the OCR models.

The workflow "Librarian terminal builds" starts on every pull request, on selected pushes and on request. Its push filters cover the Rust sources, Cargo files, toolchain, `tools/package.py`, `tools/office_bundle.py`, `tools/check_layout.py`, packaged documents, licenses and the workflow itself. The pull request change check chooses the applicable jobs. The tools lint covers changes under `tools/`, to `pyproject.toml` or to the workflow. A job that verifies the office renderer and fetches the OCR models precedes the builds. The last job, "Rust required", always runs and reports any required job that failed. The standalone Mac app has a separate local packaging step in section 12.1.

For each target the build jobs run the linter with warnings as errors, a release build, the tests, and the package check. A pull request, a push to `main` and a run on request use all four targets. Any other push uses the Linux target only. The format check runs on Linux. The build jobs that run the Office and package scripts select Python 3.12. The scripts use the standard library TOML reader introduced in Python 3.11. The workflow also builds the WebAssembly package.

The legacy Python application is checked by the workflow "CI" in the same manner: its jobs run when its files change, and "Legacy required" reports the result. The workflow "Mac App" builds the legacy macOS application on a version tag, on request, and on a pull request that changes `apps/macos/`, `src/librarian/`, `pyproject.toml` or the workflow file. It has no path filter on pull requests. Its job "Mac app changes" finds whether the build applies, and its last job, "Mac app required", always runs and reports the result. For a pull request the legacy Mac build signs locally with an ad hoc identity, checks the signed app, runs its launch probe and builds the DMG. Only tag and manual builds can import the Developer ID certificate and submit to Apple for notarization. A green pull request cannot establish Apple acceptance.

The measurements of section 9.9 are made with the scripts `tools/bench/clean_corpus.py` and `tools/bench/clean_score.py`. The example program `crates/librarian-core/examples/replay.rs` applies the recorded rounds of the fast pipeline's editor again, with the harness as it is built and without a model, and prints the resulting Markdown:

```sh
cargo run --release -p librarian-core --example replay < rounds.json
```

Its input is a JSON array with one object per section: `lines`, the section's original pad lines; `steps`, the recorded rounds, each with `outcomes`, each with `op`; and `next_id`, the first number free for new lines. The rounds are read from the table `editor_sections` and the pad from `editor_documents`. A change to how commands are carried out can so be measured on real replies at no cost. The measurements of the parser are made with the other scripts in `tools/bench/`, as described in `PARSING_FOUNDATION.md`.

The automated checks cover PDF reconstruction, fast editor commands and source ranges, text ownership across chunk boundaries, literal content, concurrent budget reservations and recovery, activation, connection checks, local OCR, image limits, page coverage, pause and resume, revisions and publication recovery. The selected-worker regression checks that local extraction leaves unrelated queued and interrupted model jobs alone. These checks do not establish editing quality or complete graphical platform coverage.

### 12.1 Build the Mac app

Use a Mac with Xcode command line tools, Python 3.11 or later, Cargo and the pinned Rust toolchain. Build the Rust program from the same checkout as the app and use a trusted, unpacked native package for that Mac's architecture. In the example replace the engines path with its actual location. Choose a new output path ending in `.app`.

```sh
cargo build --release --locked -p librarian-cli
python3 tools/package_desk.py \
  --program target/release/librarian \
  --engines "/absolute/path/to/unpacked-package/engines" \
  --output dist/Librarian.app
open dist/Librarian.app
```

| Option | Meaning |
| --- | --- |
| `--program FILE` | Required. Executable built with `gui` and the matching internal pipe and selected-worker commands |
| `--engines FOLDER` | Copy `pdfium`, `onnxruntime`, `det`, `rec` and `office`. Omitting the option builds an app without bundled engines |
| `--without-office` | Omit the `office` directory in a local development package |
| `--output PATH.app` | Required. The destination must be unused. Its parent is created as needed |

The script compiles `apps/librarian-desk/main.swift` for the architecture of the supplied single-architecture Rust program with a macOS 13 deployment target. Each invocation builds one architecture. Use a matching Rust executable and engines. The package step copies engine directories with their symbolic links. It checks the engine records against the pinned metadata. Supply a trusted matching distribution. This step does not download an engine archive. Keep the matching upstream notices. Cargo metadata supplies dependency information for the Rust notices and may need the dependency sources.

The default app identifier is `com.nampara.librarian.desk`. The version comes from the Rust workspace. Under `Contents/Resources`, `Web/` holds local interface files and `Runtime/` holds `librarian`, any supplied engines, prompts, `Cargo.lock`, `LICENSE`, the reference documents and the license notices. The default build applies ad hoc signatures to the copied Rust executable and app and runs strict, deep signature verification. This produces a local development build.

#### Test a complete Mac candidate

Use a clean checkout. Prepare the matching CLI distribution with `tools/package.py` for this Mac, including the pinned private Office bundle. Verify the archive and unpack it. Pass its `engines` directory with the adjacent `build.json`. Use the same single-architecture executable that you packaged.

```sh
python3 tools/package_desk.py \
  --program target/release/librarian \
  --engines "/absolute/path/to/unpacked-package/engines" \
  --candidate --name "Librarian Preview" \
  --identifier com.nampara.librarian.preview \
  --output "dist/Librarian Preview.app"
```

| Additional option | Effect |
| --- | --- |
| `--name NAME` | Name in the window title and application menu. Start with a letter or digit. Use 1 to 63 letters, digits, spaces, dots, hyphens, underscores or parentheses. The internal window executable remains `Librarian` |
| `--identifier ID` | Reverse-DNS bundle identifier up to 180 characters. The production identifier `ai.nampara.librarian` is reserved. A candidate also requires an identifier distinct from `com.nampara.librarian.desk` |
| `--candidate` | Require a distinct explicit name, matching unused output name, explicit identifier, Office and the matching package. Check program version and digest against the supplied package, target, pinned files, supplied notices and the Office signature. Check the isolated default profile. Load engines with an incompatible earlier library manifest and require that manifest to survive unmodified. Check DOCX and PPTX layout from the signed application. Refuse a changed input or engine set |
| `--developer-id IDENTITY` | For a candidate, use a full Developer ID Application identity or its 40-character certificate fingerprint. Sign the staged executable, required engine libraries and app with a hardened runtime and timestamp. Verify the signed runtime and each signed library. Compare them with the supplied inputs by applying identical temporary signatures to disposable copies and hashing all bytes. This accounts for changes in the Mach-O link-edit segment when signature sizes differ. The supplied package stays unchanged |

The bundle records version, target, source digests, engine and Office information, signing status and required checks in `Contents/Resources/provenance.json`. The manifest declares `notarized: false` at build time. A local signature check alone cannot establish acceptance on a different Mac. Before distributing a Developer ID build, the publisher must separately arrange notarization, staple and validate the ticket, and verify first launch from a quarantined download on each supported architecture. This command does not upload an app, publish a release or change the existing download.

To open a trusted profile directly, launch the window executable with absolute paths. Omit `--config` for the workspace's own `config.toml`.

```sh
dist/Librarian.app/Contents/MacOS/Librarian \
  --library "$HOME/Documents/My Library" \
  --config "$HOME/Documents/My Library/config.toml"
```

The bundled CLI at `dist/Librarian.app/Contents/Resources/Runtime/librarian` also provides terminal Setup and `gui`. The older "Mac App" workflow builds the legacy Python and Swift application.

## Chart inspection in a source build

The `librarian-cli/chart-evidence` feature adds two Studio commands. The native reader extracts a bounded drawing from the original PDF. The `librarian-charts` crate operates on the drawing in memory. It can propose multiple competing interpretations. The native reader checks page identity, visibility restrictions and original word references before returning [a separate JSON report](PDF_STUDIO.md#inspect-a-chart). Keep this feature out of a build that only needs ordinary PDF extraction.

## Keep a receipt for later comparison

A successful `studio export` or `studio clean` returns `receipt_blake3` in its JSON result. The writer calculates the digest of the exact bytes of `receipt.json` before publishing the folder. Save the 64 lowercase hexadecimal characters separately. Later, run `studio verify EDITION --project PROJECT --expected-receipt HEX` with that value. After a combined reread and clean, use the new project that produced the edition.

On Mac, **Verify** in a successful export or cleanup result supplies the writer’s digest and checks the publication project. **File → Verify edition…** still accepts a separately saved digest. Without one, a folder and its included receipt can agree even after both have changed. A matching digest alone establishes neither authorship nor transcription accuracy.

### Review a pinned layout

In the same feature build, `charts --schema` describes `librarian.layout_charts.v1`. The native reader validates placement against the original source and uses a private PDF snapshot for the requested pages. It repeats annotation and cover checks against the layout’s own slots. It checks the open source and the named file again before returning the report. A stopped page carries a reason. Inspecting every page does not establish transcription accuracy. See the [layout contract](PDF_STUDIO.md#review-charts-from-a-saved-parse).

### Transcript receipt with chart reports

In a `chart-evidence` build, `studio transcript --chart-page PAGE` inspects selected pages of the staged capture after the ordinary publication check. The receipt adds the digest of the exact Markdown bytes and an ordered array of reports. No flags means the ordinary receipt. The reader reopens a private PDF handle for each selected page, checks the source again after inspection and drops the capture before publishing. Report serialization shares a 4 MiB limit across the request. See the [transcript contract](PDF_STUDIO.md#chart-evidence-with-a-one-use-transcript).
