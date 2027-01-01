# Parsing reference

This document covers the input, output, reading and page reconstruction of the parser, its measurements and its limits. Sections 4.1 to 4.3 and 5 concern PDF files and images, and section 4.4 the other formats. The Librarian reference describes **PDF layout** in the Mac app and local browser in section 2.3, the terminal Parse form in section 5.4 and the `parse` command in section 6.1. Look for `RUST_FOUNDATION.md` in the repository and Mac app runtime, or `README.md` in the native command-line package.

Choose **PDF layout** or `parse` for standalone Markdown and JSON files. Choose **Import** → **Extract locally** for a searchable edition with a retained original. **Clean with AI** can also create an edition using a verified provider. The fast pipeline uses this parser when importing a PDF. A published edition can be exported again through **Export** or `librarian export ID -o FOLDER --format md|txt|okf`.

## PDF Studio projects

**Text decoding.** `rip` and `studio inspect` list `replacement_character_pages` for visible transcript blocks and cells. `studio transcript` and `studio export` accept `--fail-on-replacement`. It stops publication if the selected output contains U+FFFD. Export checks the selected edition. Correcting or hiding a block can clear the warning. An intentional U+FFFD also triggers it. Check the source for omissions and wrong letters even when the list is empty.

**Inspect a reading in Studio.** A dashed outline shows keyboard focus. A blue card highlight means Studio found the position in the PDF. For an unresolved pair, **Page shown** confirms that position. **Unaligned** means Studio lacks a reliable match to editable text. Compare both readings with the page. **Mark inspected** removes the pair from **To inspect** and leaves the saved text unchanged. Use **Reopen** to return it to that list. **Accept checked** still acts on editing questions checked in other views.

A hidden OCR layer can place a small raised character above its line. Studio uses the two adjacent words and the printed position to place it. A raised dot or ring in scanned prose can carry a `raised_mark` finding with its page, passage and original word slot. Focused rereading can spend a spare check on a detailed crop when the page's overlay survey permits it. The crop keeps both neighboring words visible. A separate one-to-three-digit reading between the same two printed words stays in the evidence for review. Check the original before editing a note number. No number is inferred from another part of the page.

On Mac, **Reread** offers separate Selective and Structure passes. **Review plan…** shows the eligible and protected pages. **Show page in original** navigates without saving. **Open page in copy** checks the saved result before opening a listed page. The first open must match the expected source digest, child revision and page count. Subsequent navigation in that open project keeps saved edits.

### Nonprinting text and image evidence

For printable PDF widgets that the form survey skips, the parser records the count in the page’s routing reasons and raises the route to at least review. This identifies a possible omission. It does not reconstruct the missing appearance. The positioned page record includes `omitted_printable_widgets` when the count is positive. Library extraction also records a finding for that page, even if it has other OCR reminders. Reimport the original to use the revised survey. Studio inventories overlays separately. Pixel-only reading does not run the survey.

Use `studio forms PROJECT [--page N] [--revision REV]` for the original PDF widget inventory. `studio forms-schema` prints the report schema. Only `studio forms PROJECT --page N --include-values` requests stored data. Keep this private output separate from exports. Compare each value with the page image. Studio does not edit PDF form fields or verify signatures.

**Printed captions.** `studio forms PROJECT --page N --captions` adds tentative links between original text or choice controls and isolated printed labels. `caption_hint.word_indices` refers to zero-based words in that page of the original `blocks.json` input, bound to `base_blake3`. `placement` describes the label relative to the control. `caption_status` reports whether the page was inspected. An inspected page may yield no links. A split label or a nearby checkbox or radio option can make a link ambiguous. Crowded, covered or unsupported material can also prevent a link. The report never adds fields to ordinary tables or edits printed text. Stored values still require a separate `--include-values` flag. Check each link against the original page.

The Studio map keeps the appearance as visual evidence and stores overlay geometry. The inventory repeats the PDF annotation survey and checks the display transform against the map. It does not flatten annotations or assign widget text to native word slots. A separately stored value and the appearance of a filled form can differ.

For Studio, unpainted native words outside a supported embedded text layer receive the `invisible` exclusion. The original slots, strings and boxes stay in the private source map. An inferred dense layer needs at least eight embedded words, at least four fifths hidden, and image support at the word center on the page. Sparse pages with one through seven hidden native words can qualify individually on a nearly page-sized scan after a bounded pixel check. A narrow letter or digit can use evidence from an adjacent multi-stroke word on its line. Explicit OCR-layer labels and prior exclusions retain their meaning. These checks can miss faint glyphs or accept stale OCR aligned over other ink.

The contents and index projections respect the hidden slots identified by reconstruction. Rotated text outside the directory survives. A figure label incorporated into a directory is accounted for once. Unplaced and unsupported words remain inspectable. Studio excludes unsupported slots from OCR matching, alternative readings and spelling evidence. A newly opened historical working view applies the geometry check after replay. It does not rewrite the archived base, its journal or existing editions.

The resident editor on macOS and Linux holds the project directory and the original block map open. Replacing either at the same path invalidates writes even when the revision string matches. Keep the draft, identify the correct project, then reopen it. A one-shot CLI operation starts with the copy it opens. See [the editor protocol](STUDIO_SESSION.md) for lock and filesystem limits.

A service with a bearer token bypasses the AI decision cache. An accompanying OCR pass has its own cache policy. The edition and review remain sensitive outputs. For machine-readable status, use `decision_cache` and, for a reread, `ocr_cache`.

Staging an image under the project lock can require an exact `--revision` pin. It only prepares the asset. Publishing the placement or replacement takes a separate history transaction. Review sheets keep saved decision origins alongside current marks. See [the editor protocol](STUDIO_SESSION.md).

For `studio clean` and `studio export`, `--image-workers 2` lets a second local PDFium process prepare the next full page of illustrations. The default is `--image-workers 1`. The extra process needs page reuse, a PDF no larger than 32 MiB and at least two page runs with a later full-page job. It consumes additional memory. A single picture can require a full page when the crop covers the page or the caption check needs pixels below the picture. The main process handles direct crops, encodes images, checks the project and saves the edition. `helper_renders` counts full pages supplied by the extra process. The option is independent of `--audit-workers` and model threads. If the image helper fails, publication stops. Retry with one renderer and a new output folder.

During `studio audit` and `studio export`, Ctrl-C requests a stop even when progress output is off. A local render already underway may finish first. Export checks again before publishing the folder. Once the folder has been installed, check it with `studio verify` if the terminal closes before confirmation.

For `studio audit`, `studio clean` and `studio export`, `--audit-workers 2` allows a second PDFium process to check embedded OCR against visible ink. Both renderers use the same verified PDF bytes. The default is one renderer. Studio keeps one renderer for PDFs over 32 MiB or fewer than two pages to check. The extra renderer changes neither the sampling rules nor the order of reported findings.

Use [PDF Studio](PDF_STUDIO.md) for an editable project outside the library queue. `librarian rip book.pdf` copies the PDF into `book.librarian` and runs PDFium on that copy. It does not call a language model. The standalone `parse` and library workflows below retain their own outputs and OCR settings.

### What the editor reads

The Mac client requests a revision-bound plan before a selected OCR job. It shows protected pages and requires an explicit selection for replacement scans. The Focused plan also tells Clean with AI when to offer existing readings by default. See [the Mac guide](STUDIO_MAC.md) for the selection limits, system check and stop behavior.

The clean audit retains `coverage` and an optional `cached` flag for each completed comparison. A reader checks the labels against the saved totals before exposing them in `origins`. Manual choices and incomplete replies have no cache label. These fields do not affect selection, scoring or the plan ID.

`studio check-held PROJECT --edition EDITION` compares unmarked, single-word holds to the printed pixels of eligible pages with the same reciprocal geometry and conflict checks as `studio plan --against`. It reads each eligible page once without using model responses or OCR caches for the comparison. It skips sensitive pages and keeps counts for noncomparable questions through explicit per-question states. Only a human can decide. Use `--plan-only` for scope and pin `--plan-id` and `--mark-revision` together to detect stale work.

If both possible selections would be held for a source check, `studio clean` skips that comparison and leaves the question open. `coverage.inspect_source` counts these questions separately from eligible comparisons and manual-only questions. `review.json` records `unscored` as `both_require_review`. The saved assessment has no model preference. The session origin is `inspect_source`. Unmarked questions appear under **Held for review** and in the default `studio check-held` scope. Clearing a prior human mark reopens the source check when both choices still require inspection. The saved assessment stays intact.

In `studio check-held` reports, a `no_distinct_match` result can carry a `reason`. The value `matches_current` means the OCR word matched the current text at a reciprocal, conflict-free location. The location uses the zero-based `original` and `optical` word slots. The value `ambiguous` includes conflicting or overlapping readings. The value `unlocated` means no usable position or counterpart. A nearby split fragment can prevent a match. This check uses the measured ink of upright words when available. A missing sighting stays unlocated even if the source already records a conflict. An older result without this field is unresolved. Repeating the same OCR reader does not independently verify the word. The command never accepts a change.

When using the bundled likelihood scorer, each reading has its own 256-token window including context. If either side cannot fit, the pair goes to review. The original text remains intact.

In the Mac review panel, **Held for review** runs `studio check-held` for withheld preferences and questions that need a source check before inference. **Manual checks** adds `--manual-only` for unmarked manual questions within the attached edition. Each action uses the chosen local reader. The host requires the corresponding report schema. The panel checks the full set of original question numbers, pages and any linked source word before displaying either report. Each group retains its own results until the sheet changes. The panel links disagreements to their original source words. Both readers must locate a word. Missing or ambiguous evidence never counts as a disagreement. Two readings outside the choices must both fit the display limit and differ to qualify. The host validates the source digest, project revision, plan ID, marks and actual reader before showing the result. A second check can be compared with the first on each card. A third reading can be shown privately. A check without eligible pages runs neither reader. The optional Paddle action requires `ocr.paddle.assets_present` from the bundled CLI. No check applies an edit or saves a mark.

After prose and contents, focused OCR uses the remaining crop allowance for suspected page numbers in scanned index entries. A number needs support from other entries in the same index run. The crop includes complete words on the same line. A second reading must agree with the proposed digit while preserving all other digits, separators and range marks. A clipped number, merged word or ambiguous match cannot qualify this way. Entries with two suspect characters stay outside this check.

Pass `--json --job-errors` before a single PDF `rip` or `studio doctor`, `image`, `reread`, `check-held`, `clean`, `verify` or `export` to request a short failure code. The flag leaves normal results unchanged. A failed import can return `librarian.failure.v1` without a path or diagnostic. Preserve the exit status. Check the project before retrying after a stop or a write error.

On linked, equal-sized pages from different originals, two pictures without text can share a place in the comparison when the same crop occurs exactly once on both pages. This keeps an inserted paragraph from moving a comparison to the next logo. The position does not identify the artwork. Inspect changes to the source pixels and check tentative page links.

Studio checks whether later drawing operations hid a text object. A set of closed, unstroked shapes can share one large bounding box. The reader checks the individual shapes before spending its pixel budget when it can verify the entire path in page coordinates. The check uses the full rounded preview window, including its four-pixel margin. If geometry or raster inspection exhausts its budget, a single `--json --job-errors` import stops with `cover_budget` and a one-based `page`. Inspect that page in a private copy of the original. This check cannot certify a redaction.

`studio compare LEFT RIGHT` reports up to twelve disjoint locations per changed page pair on the original unaligned raster grid. Each location includes a half-open pixel box, a rectangle in PDF points from the top left, and a changed pixel count. An unchanged band can separate two locations. Every changed sample counts once across locations, including marks at the page edge. An incompatible grid has no pixel count. The report also identifies up to 24 matched pictures per page with changes inside the same original crop, plus a count of further matches. These counts can overlap. Stamps, fields and overprinted text can change the rendered crop even if the embedded image did not change. Use `--interactive` for the terminal view.

In a scanned table of contents, a page number that jumps backwards can prompt a focused reread. The two neighboring entries and matching headings must locate a unique destination. Studio checks the last printed number and its adjacent label in the scan. A matching optical reading can offer a missing digit or a page number split into two pieces for manual review. The predicted destination alone supplies no text. The check uses only remaining crop capacity and leaves the rest of that line untouched.

On macOS or Linux, run `studio verify-kit KIT --sha256 HASH` from a trusted installation to check a separate Mac Studio kit. Use the root folder containing `SHA256SUMS` and the independently approved SHA-256 of that file, in hexadecimal. Studio compares the inventory with the exact paths and bytes found in the copy. It refuses missing or additional entries, links, special files and commands without execute permission for the current user. It prints the inventory digest, file count and payload bytes on success. A mismatch stops verification. No program from the copy runs. The check covers the packaged files at read time. Verify the publisher, external models, licenses and runtime behavior separately.

**Printed index subjects.** Focused rereading can spend a spare crop on a damaged first word of a scanned index entry. It checks a single word against the print and looks for the spelling on another unprotected page in the same document. A matching reading is a manual choice. The check cannot change a neighboring subject or a page number. A single slash between two terms does not trigger the check. The current rule covers Latin words made of ASCII letters with stray carets or a pair of slashes. Other readings can still need manual comparison. At reread time the supporting occurrence must be a complete visible word outside edit history and sensitive pages. A joined fragment or a word generated by a model cannot supply that support. An inconclusive crop can be tried again. A retained alternative records what was read at that time. It remains a private manual choice even if the supporting passage is later edited.

**Link destinations.** The layout keeps the original annotation. Markdown can link a label to a document anchor, web address, email, FTP address or telephone number. Other targets and addresses containing control characters contribute only the printed label. Delimiters in a target stay inside the exported link.

**Printed table headings.** The reader checks where the printed dividers start and stop. A section label can span a closed band. A range can span smaller fields when both printed endpoints and the surrounding rows agree. A gap before a unit can stay inside a centered value. Inspect the PDF before using the inferred cells. The original word positions remain available.

**Merged table export.** Default Markdown preserves grouped headings as HTML. In styled reading Markdown, each projected heading keeps the measured emphasis, link labels and raised references of the cells in its path. Plain text still omits inline styling. For a pipe table with no recorded headings, a blank heading in Markdown keeps the first observation in the body. It has no source address. Display rows for these records start at one while the first stored row remains zero. Large tables in page order are written in one traversal. An out-of-order table retains the source order within each row. Both paths keep the original cell addresses, including the repeated headings of joined pages.

**Saving results in the terminal.** If the last step cannot save `parse-history.json`, choose **View results** to inspect the completed run, or **Retry saving history** to add it without parsing again. Keep the results folder even if history cannot be saved.

**Saving results in Studio.** When writing Layout history fails, the most recent unsaved entry stays in its workspace. Open the temporary entry to inspect the files and choose **Retry saving history** after addressing the error. The retry writes the history entry without running the parser. Keep the output folder. Closing the workspace or another failed history save replaces the temporary view.

**Saved parses.** A folder parse includes the reader revision in its settings. Changing that revision prevents reuse of an earlier result. For an unchanged drawing, the worker can verify the saved Markdown and layout before opening the reader. It checks the original bytes, settings, executable and required model files first. Careful and multilingual modes still prepare the requested readers. A system Tesseract result requires a fresh read because its dictionaries can change. Use a separate output directory to keep both readings. A saved Studio project retains its original addresses and editing history. Import a fresh project for a new reading.

**Reader memory.** `librarian parse folder -o results --jobs 1 --worker-memory-mib 768` lowers the automatic threshold for each reader to at most 768 MiB, including on retry. This sampled threshold can miss brief peaks and excludes other processes such as a separate vision server. With this option the supervisor aims to check every 250 ms using native resident bytes on macOS, anonymous RSS on Linux or PagefileUsage on Windows. It checks that each reader can be measured before assigning work. If two consecutive checks on a running job fail, the supervisor stops the batch and reports the missing measurements. It stops a reader above the threshold, finishes ordinary jobs and retries the affected file alone in a fresh process with one inference thread and one reading lane. A further failure with OCR or structure enabled can produce a limited reading without those models. Inspect the file’s `attempts` and `note` in the JSON report. Rerun with more room to complete a limited reading. A low threshold can also prevent the limited reading from finishing. A limited retry or incomplete OCR pass preserves a complete Markdown and layout pair when its saved digests still match the ledger for that source path and destination, even with `--replace`. If the PDF has changed, the files still describe the earlier revision. Choose a different output folder to keep an incomplete reading separately. Reusing a result requires identical source bytes, matching settings and program version, and a compatible reader. If the reader cannot inspect or read a previous file during verification, it stops that file’s retry before staging any replacement. A missing file or a confirmed digest mismatch still requires a new reading.

**Reader reuse.** The parser checks for finished pages before it starts another page reader. When no crop is requested, the legacy PDF pass can record image regions without sending an unrendered page to OCR. An unsuccessful requested render still appears in the unread page list.

**Parallel files.** Use `--jobs` to set the maximum number of concurrent files. The coordinator can lower it to fit the estimated free memory and a shared vision server. Without a memory estimate it starts one worker with one page reader. A worker can reuse local models across pages. After reading a PDF, the coordinator closes that worker, including on a failed read. A rendered PDF can affect substitute fonts in later documents in the same process. A new process isolates the next PDF and adds startup time to an uncached batch. A verified cache hit can keep the worker available. As files finish, the remaining workers and any ordinary replacements receive the same revised allowance. The estimates help schedule work. They cannot guarantee that a large page will fit.

**Reduced reads.** When a sampled memory or progress limit forces a reduced read, the saved layout summary and the command report include that limit. Review `degradation` and `unread_pages` before using the result. Retry the same output folder with enough memory and the required engines. A completed, unchanged output pair takes precedence over a partial retry.

**Linux limits.** When sizing a batch, Librarian checks the memory limits of the process and its visible parent groups. It considers the throttle and hard limits on cgroup v2 and any combined memory and swap limit on v1. It can count clean inactive file pages toward the estimate. Hidden host limits and other processes can still reduce the available memory after startup.

**Incomplete readings.** The full terminal command `librarian --json parse folder -o results --ocr` reports a `status` for each file. `parsed` means the parser knows of no skipped work. A file can still require review. `failed` means it could not publish the requested result. `degraded` keeps a partial reading and returns exit code 1. Read `degradation`, `unread_pages` and `note` before using it.

If a degraded reread would replace an intact completed pair, the failed JSON line and the private parse ledger include `attempt`. It records the source digest, reader, engine use, degradation and both full page lists for the unpublished attempt. The earlier pair stays in place. The worker makes this decision before creating either replacement file. Interactive history keeps these diagnostics in `preserved_attempts`. Failures before a reading completes may have no attempt.

`ocr_unavailable` means the local engine was missing and pages needed OCR. `ocr_incomplete` reports pages that could not be opened or drawn for OCR. `reduced_inspection` means drawing stopped and the retry omitted the search for additional image text. `reduced_retry` means the reader stopped and retried without OCR or structure models. The page list identifies known omissions, starting at 1. A page can still have selectable text. The list can be empty for a limited retry. Pages intentionally skipped with `--ocr=selective` need no missing-reader warning. Rerun with the same options and leave saved files intact to upgrade a limited reading. If the engine set changed, use a fresh folder.

**PDF library jobs.** Before processing a retained PDF, the worker checks each page for redaction annotations. This includes resumed jobs and previously extracted documents. A redaction annotation, a page or annotation that cannot be opened, or more than 16,384 annotation slots on a page stops the job before it passes page material to an editor or model. Use a private Studio project for inspection. Painted rectangles and other ways of hiding content can escape this check. The check does not examine previously written output or a PDF rendered from an Office input.

**PDF bookmark depth.** Native PDF parsing follows the author's hierarchy, including groups without a local page target. An entry requires a nonempty title and a resolved local page. `parse --words` includes the outline in layout JSON. The reader visits up to 5,000 bookmark nodes. Outline depths above 255 are stored as 255. Markdown headings use levels 1 through 6. A fresh native import uses the revised hierarchy. Existing Studio projects keep their original map.

**Adjacent PDF headings.** In native text, two or more lines set as a single display paragraph can carry separate consecutive bookmarks. The reader can separate them before joining text when each line has a unique matching bookmark on that page, the titles match in order and the destination spacing agrees with the printed lines. It keeps the words, page and source coordinates. A partial sequence does not trigger this split. Image readings and pages with layout model regions keep their own grouping. The section list comes from visible headings, so some bookmarks can still be absent.

**Chapter openings.** Studio keeps two headings separate when each already has its own matched bookmark, even if their spacing resembles one multi-line title. This preserves both heading levels in new projections. An existing project keeps its saved blocks.

**Indexes with leaders.** Studio checks for an Index title on the current or facing page, paired Page labels or an opening letter, a clear gutter and two columns of aligned references. It reads each column down before crossing to the next one. A letter above a lone heading helps identify its indented children. The reader fits the text lines before attaching stray leader marks and uses the aligned page numbers to separate adjacent subjects. An isolated mark beyond a page number stays in the same line without changing its boundary. The reader preserves the printed slots and does not correct damaged digits. A detached printer’s imprint stays after both columns. Check misread digits, wrapped subentries and the occasional missed divider against the scan. The original rows stay in the project.

**Text beneath a painted label.** Removing one PDF text object in memory can leave the visible page unchanged. Studio checks bounded windows where one or more later filled paths enclose an earlier visible text object. A fully transparent fill with no stroke contributes neither a cover nor a table rule. The reader applies this check both when inspecting text objects and when collecting page geometry for import and export. A stroke can have its own opacity. Stroked paths and paths with unknown opacity remain subject to inspection. When a single closed four-sided clip puts the paint entirely outside the text and its inspection margin, Studio skips that comparison. Touching or uncertain bounds still get checked. It compares pixels with and without each object and requires evidence that removing the enclosing fills reveals ink from that text. White lettering can disappear against white paper even after removing a cover. If the first comparison is inconclusive, Studio repeats it on a black background within the original page budget. This second comparison can only confirm a hold. A visible or uncertain result on black still stops the import. If confirmed, Studio keeps the original evidence in the private project. The page’s `covered_text` binds each affected PDF object to its original word slots, including words that span objects. Studio marks those words as covered and requires review even when a later caption interrupts a solid fill. Direct parsing and the PDF job preflight stop on a confirmed run. An incomplete direct-object check can also stop import. Reimport older projects if their source slots cannot be checked. An unfinished PDF extraction requires the same layout, configuration and reader on resume. After extraction is complete, installing or removing an OCR engine does not change the saved reader identity. The source check still runs. The check covers direct page objects. A partial overlap, a nested form, bitmap, invisible text layer or complex clipping can still hide information. These checks cannot certify redaction.

**Inspecting retained PDFs.** The library checks the retained digest on the open file used for PDF inspection and rechecks the file and path before reusing extraction work. A changed source stops the job. A narrow filled path can still cover a full text object. The reader now considers positive-width and positive-height fills even below one point. Page rendering and short comparison windows have limits. Inspect the original for partial covers, complex artwork, hidden text and changes to forms. Studio checks for a stop request again just before publishing an import or a reread.

**Inspect dark marks.** Run `studio dark-regions PROJECT --page 5 --page 8` to review 1–32 distinct PDF pages, in order, without OCR. The JSON reports dark horizontal bands, uniform gray panels and explicit redaction annotations separately, including hidden annotations. The reader requires a confirmed page rotation and bounding box for geometry. Compare each rectangle with the retained PDF. Coordinates are top-left display points. Intersections refer to zero-based original word slots, including excluded slots. A partial intersection describes geometry only. The report contains no word strings or annotation contents. Keep it private. Status `possible_marks` or `incomplete` exits 2. Status `no_candidates` exits 0 and covers only the selected pages. The reader can miss slanted, thin, interrupted or light marks, and flag lines, headings or images. Scans may lack any underlying word slots. This command never removes text, clears a hold or certifies a redaction. Store and review the project on a trusted local volume without concurrent writers. On Windows the inspection opens the retained PDF with read sharing only. The annotation check covers every readable subtype and requires usable bounds for each redaction, including hidden ones. An unknown subtype, unreadable slot or missing redaction bounds makes the result incomplete. A known non-redaction popup outside the page can still leave a general form inspection incomplete.

**Index letters.** In the terminal choose **Reread locally → Dividers**. Use `studio reread book.librarian --mode dividers --plan-only` to see candidate gaps before the first entry for each missing letter. `--pages` limits the pages to render. Replace `--plan-only` with `--output letters.librarian` to make a copy. The mode skips protected and sensitive pages, runs without a cache and rejects `--fresh`. It requires a recognized index with at least two different uppercase Latin letter headings on consecutive eligible index pages or a single eligible page. Only entries with optical text qualify. The normalized mark needs one connected component carrying at least seven eighths of dark pixels. An upright single letter must match the source initial, ignoring case, and score at least 0.5. This is a filter. Engine scores are not calibrated probabilities. Studio adds the uppercase form in the copy. Existing row IDs and words stay in place. Compare the result to print. `reread.json` records `divider_readings` with the source slot, ink box where available, optical tokens, confidence, outcome and any new slot. Disagreements stay out of the text. Page `index_letters` in `blocks.json` preserves each inserted slot, following entry slot, original letter, reader and any reader ID alongside the word’s position and confidence. Further rereads retain this evidence while those word slots exist. A full-page rescan replaces them. Automatic tries fast Apple Vision first on macOS. `--reader tesseract` uses single-character recognition in the full CLI with local English data. `studio clean --reread` does not accept this mode.

**Navigate sections.** `studio sections PROJECT [--offset N] [--limit N]` lists visible headings in this revision in reading order. Skip zero or more entries. The default page size is 50 and the maximum is 200. `studio sections PROJECT --at BLOCK_ID` returns the enclosing path for one visible block, outermost first. A block before the first heading can have an empty path. Hidden, removed and unknown IDs fail. Each item includes the heading and last visible block IDs, inclusive PDF pages, heading level, parent ID and layer. Contents and index entries have their own hierarchy. Levels follow Markdown, from 1 through 6. The list reflects heading edits, undo and redo. It leaves the source map unchanged.

**Printed numbers in lower margins.** An isolated native number can move up or down as the page design changes. The reader checks centered numbers against uninterrupted physical and printed sequences. For a shift lasting one to three pages it requires two established numbers on each side. Each pair must agree in height. For a shift of two or three pages, at least two adjacent numbers inside the shift must also agree in height. An attached number separated from prose cannot establish the surrounding sequence. A short, aligned field label above a number can block this recovery. Retain margins to see the printed numbers in Markdown.

**Single pages.** Librarian keeps a title, address or form heading that ends with a number. To set aside a labelled line at the top of a single page, it looks for a printed page marker or a vertical separator before the number. Isolated page numbers and repeated margins in a longer document have separate checks.

**Reading index margins.** On a two-column index with aligned locators, the reader keeps short instructions above the page labels unless a marginal folio and optional centered title support a running header. Only an isolated label next to the opening initial is set aside there. An ambiguous digit in the gutter can make the reader decline this layout. Small outlying marks keep their source slots. A heading, label or page reference still needs a source check before use.

**Small print below an index.** A slanted line can leave short digits on a separate baseline. Studio checks adjacent word boxes before combining a detached imprint. If the boxes overlap horizontally or sit on separate lines, it keeps the original rows in vertical order.

**Index entries and headings.** In the section navigator, a later index entry alone cannot promote a single lowercase token in ordinary native body text to a heading. This keeps short words between examples and named command results under their actual section. Earlier contents, distinct typography, numbered sections, scans and author bookmarks retain their own evidence.

**Find headings.** `studio sections PROJECT --query "menu commands"` filters the current heading titles before pagination. Matching lowercases the text and collapses whitespace. The phrase must contain a nonspace character. The session `sections` action accepts the same optional `query`. Do not combine it with `at`. The one-based `ordinal` of a heading refers to the unfiltered list for this revision. It stays the same in a filtered list and in an enclosing path. A new revision can change it. Use the block ID and revision to jump.

**Section navigator.** In the Mac app, ⌘J opens Sections. Type part of a heading, press Return or ↓ to focus a result, then press Return to jump to its block. The page number is the PDF page. The path above the list follows the selection or the first visible block on the page. Choose a parent to jump up. Edited titles carry a green dot. The path and results use saved changes in this revision. Find (⌘F) also searches body text.

**Extraction findings.** Choose **Inspect findings** in the project or press `f` in **Inspect and edit blocks**. Choose a reason and a location with the arrow keys or Tab and Shift+Tab. Press Enter or Space to open the location. The first list counts findings. Each location shows the underlying count for that check. A visible target opens at its block ID. **Page only** opens the page at the first visible block, if any. An OCR conflict in an evidence block can lead to several locations. Each disputed word counts once. Only a unique visible owner of its linked source word is a block target. Press `p` in Blocks to save a page PNG. Esc from the location list returns to reasons. Opening a finding leaves the revision and review marks unchanged.

In **Inspect and edit blocks**, press `s` to open the list. Use the arrow keys or Tab and Shift+Tab, then Enter or Space to go to that block. Esc returns to the current selection. The session accepts the `sections` action with optional `offset` and `limit`, or `at`, inside the revision request. Use `studio section-schema` or the session action `section_schema` for the entry schema.

A whole-page OCR retry for damaged PDF text works on a private copy of the page. If the retry falls short, it leaves the existing words, conflict links and rules intact. A skipped duplicate cannot serve as a replacement word. Fresh parses use a new checkpoint revision.

On modelled tables, Librarian checks whether the proposed cell edges clip assigned words. A shared divider can move into the gap between words on opposite sides. A spanning cell constrains only its exterior edges. Conflicting word extents or a detached word leave the affected divider in place. This adjustment leaves drawn grids, table text, word assignments, spans and header roles unchanged. Use the linked words to inspect a cell whose boundary remains uncertain.

Studio preserves the printed hyphen in Transcript when a list item ends partway through a word at a column break. Reading can join the item to its single unedited continuation on the same page. The joined range links to both blocks. Filtering out the continuation leaves the printed mark visible.

**Time a new import.** Run `librarian --json rip INPUT.pdf --output NEW.librarian` and inspect `stages_ms`. Its consecutive wall times add to `elapsed_ms`. They cover setup, copying and hashing the snapshot, parsing (including any requested OCR and progress callbacks), projecting the editable blocks, validating the map, initializing the files and schemas, checking and composing the transcript, then publishing with the final disk syncs. `parser` gives detail within the parse stage. Count it once. Each completed import has its own clock. Process launch, queue time and printing the report fall outside it. A zero can mean less than one millisecond. Timings stay out of project bytes and revision IDs.

For an automatically selected picture with one visible caption, an illustrated Reading export examines the paper at full resolution. It protects the original label boxes. To exclude tips of linked caption letters at the bottom edge, it checks for continuing strokes in the verified page below. The check adds no pixels to the published image. Moved captions keep their original word coordinates. The receipt names the margin method `linked-paper-v2` and records any cut in `source_crops`. The method can change margins when an old project is exported again. Keep any previously issued edition and its receipt. Transcript, manually set crops and supplied replacement files keep their original bounds.

Fresh Studio imports separate a distant glyph from an upright word when the vertical gap exceeds the incoming character size, with a one-point minimum. This keeps a chart label above its axis tick in a separate word box. Existing projects retain their saved words and review locations.

Tesseract must support TSV word coordinates. Librarian requests this output directly. A local `TESSDATA_PREFIX` can point to a folder of trained data without a separate `configs/tsv` file. The Tesseract reader reports an error if the coordinate header is absent. The optional multilingual pass keeps its first reading if the specialist cannot return word boxes. Re-run older parse folders once to refresh results made before this check.

Local likelihood cleanup checks the model and scorer before consulting saved decisions, even when every comparison has already been cached. Choose regular files for both. A symbolic link as the final path component is rejected. A changed input during comparison stops publication.

Local likelihood scores are saved under the project lock after the scorer exits cleanly and the project revision is checked. A validated fresh skip retires its matching saved result. Once a comparison finishes, Ctrl+C allows a five-second grace period for the scorer to close and save progress. Use the default cache mode to reuse completed decisions. If a refresh fails or times out, older entries can remain. Retry with `--fresh` to recompute them.

`studio check-held PROJECT --edition EDITION --manual-only` checks unmarked manual questions within that edition. Its `librarian.manual_optical.v1` report uses the original question numbers and the same controls as the default report for held readings. Multiword changes, ambiguous boxes and protected pages cannot confirm a reading. The check treats a scan as ambiguous when it covers more than a quarter of another word’s width and at least half the shorter box’s height. A difference with `matches_alternative` supports only the indicated occurrence. The check leaves every question unchanged. Numbers still require a human decision.

In the terminal proof sheet, press `v` on a question to see the original print above the current and proposed readings. Use `+` and `-` to zoom, the arrow keys to pan and `0` to fit. Use `[` and `]` or Page Up and Page Down to compare prints within the current filter. Choose a repeat with `r` before opening the print to compare just that pair. Zoom carries forward and each new crop starts centered. Esc returns to the last question displayed. This view uses the original word positions and writes no image file. It does not change marks or selections. Sensitive pages and questions without a verified word location stay closed. For a full-size page, leave this view and press `p` on the proof sheet.

In `studio review`, press `r` to browse repeated changes in the current filter. Select a pair, then a location. Each location keeps its question number, context and review state. Use the arrow keys to move between matches, `p` to save the source page and `m` to return to the filter. Opening the list does not select an edit.

The reader list in `--help` reflects the executable. Restricted Studio uses Apple Vision on macOS and bundled PaddleOCR elsewhere for `auto`. The full CLI can also use Tesseract. For `model_runtime`, check the required local helper and its execute permissions before changing the GGUF. An absent optional ranker still allows normal fallback.

PDFium can return a single printed character as two successive UTF-16 units. The native PDF reader joins a valid surrogate pair only if both positions come from the source and share the same positive ink bounds, a known font name and the same rendering mode. This can restore mathematical letters and other characters above U+FFFF. It does not determine formula order. Older parse receipts require a fresh read.

Run `librarian studio schema` for the running worker’s block and patch schemas. A project keeps the schemas from creation. Use the live patch schema for new operations. `insert_crop` takes a new `id`, `page`, `bbox` and `alt`. The initial rectangle selects part of the original PDF and places the picture. Use `crop` to change the source and `place` to move the result. The session `schema` action and page-scoped `markdown` require a revision. In Compare, Read and Transcript show saved text for the current PDF page. A preview stops at the page boundary.

In terminal review, `u` switches between questions and read-only Evidence when both are available. `f` cycles filters. Pending hides marked and selected questions. Inspect unaligned evidence with `studio plan PROJECT --include-alignment`. Keep those readings private. When two readings are plausible, a saved model preference can appear as `held` with a final decision of `review`. For candidates from OCR, the document or the English lexicon, Studio holds either model choice if the readings differ only by one inserted or deleted letter. Verify the source before choosing.

The `rank-only` build limits AI comparisons to local likelihood scoring. Stage it with `--rank-only` and `--inference` in `tools/package_studio.py` or `tools/package_workbench.py`. Either packager accepts `--structure-engines PATH` for ONNX Runtime and the layout and table models. Add `--paddle-engines PATH` alone or alongside that option for the PP-OCRv6 small text detector and recognizer. Point it at the unmodified `engines` directory from `librarian engines install`. The kit includes one shared ONNX Runtime. For a second reading of held words, use `studio check-held PROJECT --edition EDITION --reader paddle`. The check makes no edits. Use `studio doctor` to check the installed mode. The Mac app checks the files listed in its Runtime inventory and rejects unexpected entries. Keep the original PDF, unreviewed `raw.md`, review records and receipts in working storage. A receipt can include source and edit details even for a text-only export.

On import, Studio can link adjacent paragraphs in an embedded OCR layer when the sentence remains open, margins and line spacing agree and the next word fits the wrap. Reading follows these links. Transcript and the editable blocks keep the source boundaries. Existing projects keep their original layout.

Keep `source.pdf`, `blocks.json`, `history.json` and the assets together. The block map holds the original page words, geometry, extraction findings and initial blocks. On open, Studio checks the PDF against the map and the map against the history, then replays active edits. Word and table cell references still point into the source page after edits. The page view returns original rectangles keyed by block ID in `source_boxes`, alongside the replayed `blocks`. Insertions have no parser box. A new source crop records its own source rectangle. The map is derived in memory and does not change the stored schema. `raw.md` is the initial transcript. Editing it does not modify the project. Keep `blocks.schema.json` and `patch.schema.json` for clients. The [local session](STUDIO_SESSION.md) supports revision-checked queries, source previews and changes without reopening the book for every read.

Use `librarian studio template book.librarian` to start a patch for the current source and revision. Check the live patch schema and submit the patch with `librarian studio apply book.librarian edits.json`. The changes form one transaction. `studio undo` and `studio redo` take the project and `--revision` with the current revision from `studio inspect`.

### Optical evidence and coverage

`rip --ocr off` is the default. It retains embedded OCR. `--ocr missing` reads raster placements without adequate text. `--ocr all` also checks placements with text. Neither option requests a fresh transcription of every page. A local reader can supply missing words or record competing readings for review.

`librarian studio reread book.librarian --scan-pages 12,20 --plan-only` lists full-page readings and any protected pages. In the terminal choose **Reread locally → Scan pages**. For a new copy, replace `--plan-only` with `--output child.librarian`. Use one-based PDF page numbers. Omit `--mode` and `--pages`. A selected page with edit history, covered text, a redaction or an incomplete annotation check stops the operation. The child replaces each selected reading from the rendered page and drops its links and outline entries. In `reread.json`, `words_replaced` counts active words in the original selection. `words_added` counts new active words. Inspect every page listed under `scan_no_text`. A partial rescan cannot stand in for the full optical project used by `--against`.

Run `librarian studio reread book.librarian --plan-only` before choosing a new project destination. The default `--mode focused` adds checks of suspect text to missing regions. Those extra crops check existing word positions. Identical readings can corroborate an existing word. Conflicts retain both readings. On the [restricted Mac runtime](STUDIO_OFFLINE.md), automatic OCR uses the sibling Vision worker. `--mode missing` limits work to unread placements needing text. `--mode all` selects all unread placements. Focused and all can also check list markers. Each of these modes skips pages protected by edit history and checks that replay will not redirect saved edits. The new project retains all pages even with `--pages 1,3`.

Under **Reread locally**, **Selective** and **Structure** skip pages with edit history or sensitive content. The plan lists these pages in `protected`. Both modes preserve the input, run without caches and reject `--fresh`. Use `--plan-only` to inspect the work without engines. Replace it with `--output` and a new path outside the project to run.

`studio reread --mode selective` evaluates unread placements together before OCR. It considers image size, page density and existing text coverage. A suspect transcript selects every unread placement on that page. Studio keeps original words, records agreements and conflicting readings, and can add missing words. Some images may remain unread.

`studio reread --mode structure` uses installed layout and table models without OCR. Omit `--reader`. The plan lists candidates in `structure_pages` and maps other unprotected pages to `unopened`, `no_readable_words` or `sideways` in `structure_skipped`. A page counts as sideways when more than half its readable words have nonzero `quarter_turns`.

During execution Studio checks display geometry, renders each candidate and measures tables without prior model regions. It validates inferred regions and reconstructs layout from existing word slots. Reading order and table cells can change. A failed check stops publication. The top-level `structure_pages` in `reread.json` lists processed pages even if inference found no regions. Empty structure lists and maps are omitted.

A printed price column can continue below the item grid. The native reader checks the closing rules, aligned labels, currency signs and column edges. When the evidence agrees, the item headings stay over their own columns and a separate two-column table holds the summary. Its first amount is data. A blank amount stays blank. The final open row requires two borders ending together at a plausible row height. Labels must have space to their left and align with the prices. Empty spacing rows after the last item may be omitted.

Across a page break, the parser can recognize a numbered schedule even if the opening record looks like a column label. It requires three consecutive numbers on each side, two more text columns in the opening record and compatible page and column positions. The schedule keeps its original header. Each record retains its page and source cells.

On native pages without layout proposals, the parser checks numeric rows against the drawn columns before using whitespace to infer a table. For a ruled heading above unruled rows, each record must fit the leaf columns. The reader stops at a full-width separator and declines ambiguous leaf headings. An enclosing frame may surround the whole table. A competing grid, an overlapping figure or an unassigned readable word can prevent the join. When full-width backgrounds cover every row below a ruled header, the reader can use the backgrounds to separate records in a tall cell. The boundaries must agree with the drawn columns and cell edges. Each row needs a label, and two rows must show separate numbers in one original cell. With two levels of ruled headings, a period can stay over several columns when distinct years span the same repeated measures and all words fit the painted rows and heading cells. The reader can restore a raised number after a short native cell label when the number and label came from the same line and no column rule separates them. A numeric label outside a dated group cannot establish a measurement. The reader declines to split the background bands when a wrapped label or multiple separated amounts conflict with the proposed rows. A repeated heading can be removed across a page break only when the heading rows form a prefix. Data between section headings stay in the reading copy.

For managed engines, `engines install` stops on an unrecognized or missing archive checksum in an existing manifest. Keep that engine folder and move it aside before reinstalling the pinned version. The installer can still update recognized versions listed for upgrade.

Every reread copies the full PDF. Its raw transcript can include text from before manual edits. Keep the copy private. Every child with retained PDF readings uses PDFium to check for later fills. This includes pages outside the work plan and saves with no OCR work. Scan replaces the selected pages with new readings of rendered pixels. If the check fails, inspect `source.pdf` and import a new project. Saved inspection IDs in `inspections.json` carry over. Only matching pairs appear as inspected. `studio clean --reread` includes `detached_pages` in the result when a continuation was removed.

During `studio reread --progress`, the `saving` step has no page number. Wait for a successful exit before using the new project. With `--json --job-errors`, `refinement_check` and `protected_continuation` include the one-based PDF `page` that blocked the copy.

For a short title in the bottom margin of a hidden OCR layer, Studio checks compatible running rows on both sides within four pages. It ignores a separate trailing page number for comparison. The title must match established footers on both sides or a nearby heading. Inferred matches cannot corroborate another recovery. The transcript retains running text.

Rebuilding selected pages can replace the next visible block after a page break. Before replaying edits, Studio checks links across the splice by page, role, layer and rectangle. Paragraphs must still start with the same source word slot and token. Tables must retain their grid and cells. Studio clears incompatible links. For a tight join, it can restore an omitted line-end hyphen from the original word when the stem and visible evidence agree.

After any reread, check `detached_pages` in `reread.json` or **Check page breaks** in the desk. These list pages where a paragraph or table lost its continuation. The list can include an earlier page outside the selection. If detaching would change a protected page, the reread stops without publishing a child.

`studio inspect` counts native, embedded, locally recognized and excluded words separately. In the export receipt, `unexamined_raster_pages` can include scans behind usable text. `pages_needing_ocr` lists only pages with unread regions that still need text. Check `pages_without_text` and `pictures_omitted_from_text` before relying on `text.md`. Empty lists do not establish transcription accuracy or completeness. `studio clean` compares eligible alternatives from `studio plan`. Human-only and marked questions skip inference. A likelihood comparison scores the supplied text directly. Chat comparisons ask the selected model to choose. Both publish a separate edition and a proposed patch. Neither changes the original map or the working text.

### Form and annotation coverage

Studio stops `studio export` and `studio clean` by default for redaction marks, covered words, text on a blank preview or missing or incomplete annotation surveys. Inspect `sensitive_pages` with `studio inspect`. Use `--sensitive-copy` for an internal working copy only. That option permits model requests during cleaning and leaves the content intact. `coverage.sensitive_pages` and `sensitive_copy` appear in the publication receipt.

New Studio page inputs have an `overlays` inventory. The survey examines at most 16,384 annotation slots. It skips links and retains up to 2,048 other items per page. Each has an original index, kind, visibility flag and optional clipped view rectangle. Missing geometry on a visible item, an unreadable slot or reaching a limit before completing the survey leaves `complete` false. Absent inventories in older inputs mean unknown coverage.

A visible form control can add a picture with nearby labels. Incomplete surveys can keep a full page picture. Check the appearance in the source, especially when fields depend on a viewer. The inventory reads no field value, note body, signature payload or attachment. Other PDF layers, the original and rendered images can contain these data.

The Studio export receipt lists affected pages. `redaction_word_overlap_pages` reports intersections between surveyed redaction rectangles and original word boxes. `redaction_overlap` findings supply page word indices. Hidden redaction annotations also count. `incomplete_redaction_check_pages` lists pages that exceeded the four million word and rectangle comparison limit. Check inventory gaps separately. Unmarked pages may still contain covered text. Keep all files private. Studio cannot apply or certify redactions.

For an illustrated table, `studio inspect --page` and the session `page` request can return `table_symbols` keyed by block ID. A symbol identifies a zero-based `row` and `col` and a source `crop` in page points. Read this map again after an edit or undo. Replacing the cell text removes that symbol from the illustration. Other cells retain their own source crops. The Mac cell navigator uses one-based row and column numbers. A position inside a merged cell selects the full span.

Use `studio review` to inspect individual readings, or `studio mark` with the plan and mark revisions to save progress. `studio select` builds a guarded patch and `studio accept` commits a choice immediately. Reopen the current plan after changes. An edition is tied to its original revision. An unambiguous remaining reading in a partly corrected block can still be reviewed.

Treat an unreadable native glyph with visible ink as unresolved evidence. On supported pages a local reread can supply an alternative that requires human approval. Text previews follow the original word coordinates when blocks move. A preview with `whole_page_fallback` covers the page.

`studio verify EDITION [--project PROJECT] [--expected-receipt HEX]` checks the exact file inventory, BLAKE3 digests and proposal consistency. `--project` also matches the source, original blocks and active revision and replays the proposed changes. A changed mark can block application without changing the text revision. Verification rechecks the receipt at the end. With `--project`, it checks all files and image digests after opening the project, then rechecks Markdown and proposal files by path. The command does not lock the edition. Keep it closed in other editors during verification. Store the receipt digest separately. Verification cannot establish authorship or transcription accuracy.

In the desk, Ctrl+E or F2 applies a text draft. Ctrl+D or F3 saves a separate copy. Esc asks before discarding a changed draft or pending review selection. In review `p` saves the full source page, Page Up/Down scroll, and `s` selects eligible suggestions across filters after confirmation. **Check a saved edition** compares an edition with the open project.

## 1. Purpose

The parser reads a document file and produces a typed description of its contents in reading order: titles, headings, paragraphs, list items, tables, code, captions, footnotes, pictures and page furniture. For a PDF it works from the text and drawing instructions in the file. For the other formats it works from the structure the file declares. On request it also reads scanned pages with a local OCR engine and finds tables and page structure with local models. Everything runs on this computer, and no service is contacted. The output is the same for the same input and options on the same computer. Careful reading of scans is an exception, because `llama-server` does not promise it.

The parser is the base layer of the program. On 2026-11-08 the owner directed that every later function, including OCR, picture description and copyediting, be built on it and be applied only to the pages and regions the parser identifies as needing them. Two of them are connected. Local OCR reads scanned pages on request (section 4.1). The fast pipeline of `clean` takes the parser's Markdown for a PDF, cuts it into sections at the headings the parser found, and copyedits it. Picture description, and the application of a model to the pages and regions that routing names, are not connected. See sections 9 and 10.

## 2. Input

The parser accepts files with these extensions, in any letter case.

| Kind | Extensions |
| --- | --- |
| PDF | `pdf` |
| Word | `docx` `docm` `dotx` `dotm` `doc` `dot` |
| PowerPoint | `pptx` `pptm` `ppsx` `ppsm` `potx` `potm` `ppt` `pps` `pot` |
| Excel | `xlsx` `xlsm` `xltx` `xltm` `xlsb` `xls` `xlt` |
| OpenDocument | `odt` `ott` `odm` `ods` `ots` `odp` `otp` `odg` `otg`, and the single-file forms `fodt` `fods` `fodp` `fodg` |
| Rich text | `rtf` |
| Web and books | `html` `htm` `xhtml` `epub` |
| Mail | `eml` `msg` |
| Data and text | `csv` `tsv` `txt` |
| Images | `png` `jpg` `jpeg` `tif` `tiff` `bmp` `webp` `gif` |

For formats other than PDF the content decides how the file is read, and the extension only where the content does not show it. A Word file saved as XML or named `.doc` while holding RTF or HTML is therefore read. Word files older than Word 97 and Excel files older than Excel 5.0 are refused. **PDF layout** in the graphical interface accepts PDF files only.

An image is read as a scanned page, and its text only with `--ocr`. The orientation recorded in a JPEG or TIFF file is applied. A TIFF file gives one page for each image it holds, except reduced previews, and the ratio of its two resolutions is applied, because fax pages are often stored at half height. Group 3 and Group 4 fax, LZW, Deflate, PackBits and JPEG compression are read. A TIFF page that cannot be read is left blank and named in the routing reasons of the page. Of an animated image the first picture is read. An image may be at most 16,000 pixels on a side.

A file is refused, with the reason stated, when it is password-protected, when it is damaged or is not a PDF, when it uses a security scheme the PDF engine does not support, or when the PDF engine cannot read it for another reason. The other formats are refused when they are password-protected, damaged, or not of a kind listed above.

The PDF engine is PDFium. A Mac release candidate uses its own bundled PDFium, OCR runtime and models even if earlier engines are present in a library. In a development build the terminal and the trusted graphical launch profile look in the workspace `engines` folder and beside the program. Other folders opened in a graphical session use the PDFium and Paddle engines bundled beside the executable. For local OCR the parser tries Paddle and can fall back to Tesseract on the process search path. In the native Mac app, open setup for the trusted launch profile to check the engines. A development installation can also install missing engines there. Browser connections, private Portals and other folders opened within the app cannot install engines through setup.

## 3. Output

### 3.1 Files

For a source `NAME.pdf` and a results folder, the parser writes `NAME.md` and `NAME.layout.json`. Section 6.1 of the Librarian reference gives the names used when two sources share one, and describes the record `librarian-parse.jsonl` that the parser keeps in the results folder. On retry a matching member is reused and a missing member is written. An intact pair recorded as limited can be upgraded when the source and settings still match. Other conflicting files are preserved unless `--replace` is given. Layout JSON records the source and Markdown BLAKE3 digests. Timing differences are ignored when comparing a repeated parse. On the command line, omitting the results folder prints the Markdown of one document.

#### Inspect a PDF in the graphical interface

1. Open **PDF layout** and choose **Parse a PDF**. Select one file or a folder. In a browser or private Cursive Portal, enter its path on the host. The suggested results folder is `Layout` inside the library.
2. Expand **Options** to include subfolders, read raster regions with local OCR, include positioned words in JSON, mark page boundaries, retain running headers, footers and page numbers, or produce plain Markdown. **Review files** lists the PDFs. All files go to one results folder. Two inputs with the same name receive different result names.
3. Choose **Parse PDF**. **Stop after this PDF** lets the files in hand finish and retains completed outputs. Closing the Mac app or stopping the browser host also requests a stop after the files in hand. Leaving the browser page alone keeps the host running.
4. Open a run in **Layout history**. Select a file and page to see reading order, element roles, text, coordinates and routing reasons. **Markdown** opens the text. The Mac app can reveal both files in Finder. Failures and skipped files are counted separately.

The graphical interface and terminal Parse form share the latest 20 results in `parse-history.json`. The history identifies output files by path. Keep the pair together in its recorded folder. The graphical reader checks the derived names, layout source and page count, and the Markdown digest before displaying the result. It limits history reads to 128 MiB and a layout file to 512 MiB. In a folder outside the launch profile, earlier external results are unavailable. Results under that library and those made in the current session remain accessible. Standalone parsing keeps no library copy of the original and adds no search entries.

#### Reopening a layout

The graphical reader verifies the output paths, layout source and page count and checks the Markdown BLAKE3 digest. New parse history records retain a digest of the layout bytes. For a record without this field, the first successful reading in this open library supplies the comparison. That check cannot establish which bytes existed before the first reading. Moving or altering a recorded file can prevent inspection. Open a fresh parse when the original outputs are lost.

A library keeps one active page index. Page data above a 12 MiB memory budget can spill into an unnamed temporary file. The first request reads and verifies the layout. Later page requests reuse the index and retrieve the selected page. On Unix the host checks device, inode, length and high-resolution modification and change times. If both timestamps lack fractional seconds it also checks a digest. Other targets use content hashes. The host reopens the paths and rechecks file identity before reuse. A replacement or a detected change requires fresh verification. Each published-book table lookup has a separate, bounded projection cache. These indexes are disposable. Neither changes the original PDF or the edition.

In the CLI, Ctrl+C requests a stop after the files in hand. It returns status 1 even when the last file completes. A second Ctrl+C stops immediately.

Use one writer per parse folder. The parser locks its ledger before assigning names. It refuses links and special files at output locations, and it stops on an invalid complete ledger record. On restart it can finish a missing final line break or discard a truncated JSON tail. Leave the ledger in place.

The parser checks the source and both result digests before skipping a file. Checkpoint identity includes the parser revision, package, layout schema, platform, settings and applicable runtime files. A different engine, a missing optional recognizer or an earlier warning can require a new pass. System Tesseract installations can change outside the project, so those readings run again.

Each attempt writes into a private staging folder. The parser gathers up to 16 finished pairs or 64 MiB at a time and starts flushing after 200 ms even if replies continue. A single larger pair goes alone. Each file is synchronized before publication. On macOS a final full sync covers the group before installation. Unix synchronizes the affected output directories. The parser checks the delivered bytes and synchronizes the ledger before reporting success.

A limited retry cannot automatically replace existing results. For a complete retry of a limited result, the recorded source, program and settings must still match. A file that already matches the new reading stays in place. The check ignores parser timings in the layout. Each file to replace must match its old digest. This lets the parser complete an interrupted upgrade.

A crash can leave just one member of a pair. Retry into the same folder to supply a missing member when the survivor still matches. Compare conflicting results in a separate folder. Use `--replace` only when deliberately replacing existing work. A stopped process may leave a private `.librarian-parse-*` directory. A new run leaves it alone. Inspect it before removing it yourself.


#### Inspect an imported edition

Open an edition or search result, select a passage or table cell, and use **Find a word or cell** in **Source**. When a page or region is recorded, **See original** or **See cell** displays the corresponding evidence. **See cell** also marks the verified edition position. A distant choice in a Markdown table loads the group containing that cell. The [reader guide](RUST_FOUNDATION.md) describes the groups and the cases that leave nothing marked. **Edition details** → **Verify original** reports the retained path and BLAKE3 digest. Early editions may have only the retained file. The accepted text in the reader stays available when the source cannot be verified.

Library publication checks each distinct referenced image and installs images before the document. On macOS it stages up to 16 images at once on the destination volume. It syncs each temporary file and requests a drive flush before installing a batch. Publication preserves conflicting files. A stopped export may leave unreferenced images. On retry, identical images can be reused. If a file is incomplete or differs, use another output folder or preserve and move that file aside. A hard stop can leave hidden temporary files starting with `.librarian-image-` or `.librarian-document-`. The next run leaves those private files alone. After installing the last batch, the writer rechecks the linked files. Keep the output folder private while exporting. Changes to the folder and its files can still race publication. Repeating an OKF export compares the existing bundle with the edition and its images before making another set of image copies.

Markdown and OKF export copy only figures and linked images retained for that edition. The writer resolves references across the assembled Markdown. A source Markdown file with image URLs under `assets/` keeps those URLs and gets a review note on new import. Supply the linked files separately. A matching filename in another job does not authorize a copy. The writer also checks image evidence kept for passages that could not be resolved. When importing a saved web page, keep the supporting pictures beside the page or in a companion folder outside any Librarian workspace.

Use `librarian review JOB` for a finished library job. In the terminal, choose **Review notes** on the document menu or result screen for a job marked **Needs review**. The list puts specific findings first. General OCR reminders share one line per reading method. A block can contain both kinds of OCR or have additional findings. Only blocks without a specific finding count toward the general-only total. The list leaves the job status and saved findings intact. `clean --body-only` and `output.review_notes = false` omit the list from Markdown. Both keep the record in the library.

`librarian --json review JOB` returns `librarian-review-v1` with block counts, a summary and ordered entries for flagged blocks. Each entry has a one-based `number` for the list, the zero-based `block` for `librarian passage JOB BLOCK`, source `pages` when known and every original message with its category. A finding has a page only when the stored layout confirms that specific notice. For other messages, consult the entry’s pages and the original wording. The CLI opens the database read-only. This command is separate from `studio review`.

The library reads saved paragraphs in Word content controls in order. It uses stored field results and skips field instructions, deleted text and move sources within those controls. It does not update fields or reproduce the original layout. The review list groups matching consecutive content-control notices. Reimport the original to use the revised Word reader.

Search hits identify a job and a zero-based block. `librarian passage JOB BLOCK --json` returns the recorded parser element, source region, page and excerpt for contributing blocks when available. `--find TEXT` lists matching source cells with their original row, column and any recorded page rectangle. A PDF or image match can also include `display`, its verified zero-based position in the edition. To identify one occurrence of a repeated value, use `--cell LINE,ROW,COLUMN`. Count the first line of the table within its block, the displayed row including any header, and the entry within that row, starting at one. Skip the Markdown separator and any position occupied by an earlier spanning cell. For the first source image of an exact entry use `--cell-image 0`. The [reader guide](RUST_FOUNDATION.md) describes edited tables, ambiguous locations and older editions. `--source-image N` and `--cell-image N` render the selected place from the retained original. Add `--open-image` to view it or `--open-original` to open the complete original. In the terminal search, Enter opens a hit, **s** shows its sources, **f** locates another quotation or value, **i** opens the selected source or cell image, and **o** opens the original. Before opening a retained original, Librarian checks its BLAKE3 digest. If the recorded copy is damaged, re-importing the intact source keeps the damaged file and supplies a verified replacement for earlier editions.

### 3.2 Markdown

| Element | Written as |
| --- | --- |
| Title | `# text` |
| Heading | One to six `#` characters by level, then the text |
| Paragraph, caption, footnote | The text. Consecutive paragraphs that are lines broken on purpose, as in an address, are written as lines of one paragraph, each ended by two spaces |
| List item | `- text`. A printed number or letter label is kept after the dash |
| Code | A fenced block |
| Table | A pipe table. A table with merged cells or multiple header rows is written as an HTML table |
| Picture | An HTML comment giving the page and the position. Labels printed inside the picture follow |
| Header, footer, page number | Omitted, unless furniture is requested |
| Hidden text | Omitted |

In paragraphs, captions, footnotes and list items, bold, italic and monospaced runs are marked with `**`, `*` (`***` for both) and backticks, and a link is written as `[text](address)`. A link whose printed text is its own web or mail address, with or without brackets around it, is written once, as printed. Printed list labels retain their styles. Table cells, including header cells, carry inline marks. Titles and headings omit bold and links. A single fixed-width span over a multiword alphabetic heading is rendered as prose. An inline code run can carry a deletion, link or script. A raised ordinal suffix keeps its superscript when the PDF records that position. In a pipe table the first row is the header row, and a line break inside a cell is written as `<br>`. A paragraph that continues on the next page is joined into one. A table that continues on the next page is joined into one, and repeated header rows are dropped together. A change of unit headers starts a separate table. With page markers requested, `<!-- page N -->` is written before the first element of each page; no marker is written where a paragraph runs on across the boundary.

The plain option omits inline marks and picture comments.

### 3.3 JSON

The optional word exclusion `{"coincident": n}` records a second painting of letters in native slot `n` of the same page (zero-based). Both original slots and their rectangles stay in the map. Only the full reading contributes to ordinary Markdown. The reader checks the positions, bounds, drawing modes and text of individual glyphs against a second adjacent word. It can recognize a stroke over a fill, or an identifier in which PDF-generated spaces coincide with printed hyphens. Disagreeing characters, uncertain slot assignments and links remain separate.

The file `NAME.layout.json` has two top-level members, `summary` and `document`. With the words option it also has `pages`, `fonts` and `outline`. The schema name is `librarian-layout-v2`. Coordinates are in PDF points, with the origin at the top left of the page.

`summary`:

| Member | Meaning |
| --- | --- |
| `source` | Path of the document |
| `pages`, `words`, `elements` | Counts |
| `ocr_pages` | Count of pages read by local OCR |
| `structure_pages` | Count of pages read by the page structure models |
| `roles` | Count of elements by role |
| `routing` | Count of pages by tier. See section 5 |
| `hyphens` | Line-end hyphens `joined` and `kept` |
| `model_calls` | Always 0. It counts requests to a model provider; the local models of section 4.3 make none |
| `timing_ms` | `open`, `extract`, `layout`, `total` |

`document`:

| Member | Meaning |
| --- | --- |
| `schema`, `format` | `librarian-layout-v2`, and the kind of file read: `pdf`, `docx`, `doc`, `rtf`, `pptx`, `ppt`, `xlsx`, `xlsb`, `xls`, `odt`, `ods`, `odp`, `odg`, `html`, `epub`, `eml`, `msg`, `csv`, `tsv`, `txt` or the extension of an image |
| `pages` | For each page: `number`, `width`, `height`, `words`, `tier` |
| `elements` | The elements, in reading order |
| `routing` | For each page: `page`, `tier`, `reasons`, and `regions` where the tier applies to part of the page |
| `stats` | Totals, the measured body size and line pitch, and the accounting counts of section 6 |

Each element:

| Member | Meaning |
| --- | --- |
| `id` | Identifier, unique in the document |
| `page` | Page number, from 1 |
| `role` | `title`, `heading`, `paragraph`, `list_item`, `table`, `code`, `caption`, `footnote`, `picture`, `header`, `footer`, `page_number` or `hidden` |
| `level` | Heading level, 1 to 6 |
| `text` | The text. For a table, the cell texts |
| `bbox` | `x`, `y`, `w`, `h` |
| `order` | Position in the reading order of the document |
| `font_size`, `bold` | Dominant size and weight |
| `spans` | Inline styles: `start` and `end` byte offsets into `text`, with `bold`, `italic`, `code`, `superscript`, `subscript`, `underline`, `strikeout`, `highlight` or `link` |
| `rows`, `cols`, `cells` | For a table. Each cell has `row`, `col`, `text`, `bbox` and, where they apply, `rowspan`, `colspan`, `header` and `spans`; with the words option, `words` |
| `continues` | The element is completed by the next body element |
| `tight` | The join to the next element completes a word and takes no space |
| `stacked` | The element is a line that follows the line above it in one group, as in an address |
| `origin` | `native`; `ocr_layer` for invisible text laid over a scanned page by an earlier OCR; or `ocr` for text read from the page image by local OCR. The value `model` is defined for later use and is not produced |
| `evidence` | `layout` (measured from the page), `ruling` (a drawn or scanned grid), `declared` (the file's bookmarks) or `model` (a table read by the table model of section 4.3) |
| `confidence` | A number from 0 to 1. Embedded OCR-layer elements are capped at 0.8. For an element containing new OCR words, the lowest of the layout confidence and those word scores is retained |
| `words` | Indices into the page's word list. Present with the words option |

A member at its default is omitted: `level` except on headings; empty `spans`, `cells` and `words`; `rows` and `cols` of 0; false `continues`, `tight` and `stacked`; false span flags and an absent `link`; a cell `header` that is false; `rowspan` and `colspan` of 1.

With the words option, `pages` holds for each page:

| Member | Meaning |
| --- | --- |
| `number`, `width`, `height` | The page |
| `words` | Each word: `text`, `bbox`, `font` (index into `fonts`), `size`, `line`, `baseline`, `hyphen`, `origin`, `confidence`, and `hidden` or `rotated` when true. `quarter_turns` gives the clockwise quarter turns of sideways text. `leftward` is true for a word that was rebuilt in a line read from right to left. `reread` is true for a word taken from the careful reading of section 4.1. `scripts` lists raised parts, and with `lowered` lowered parts, as byte ranges. `marks` holds `underline`, `strikeout` and `highlight`. Optional `excluded` records `"no_contrast"`; `"filled"` for the dots or line of a blank that a form field fills; `"undecodable"` for a word of a font without a usable mapping that local OCR has read instead; or `{"ocr_conflict": n}`, where n is the zero-based index of the retained reading in the same page's word list |
| `images` | Image positions |
| `raster_regions` | Displayed image regions considered for OCR. Each has a `bbox`, a `status` of `unread`, `no_text`, `native_covered` or `recognized`, and a `ruled` flag. An optional `rejected_strips` array holds Paddle detector boxes without accepted text. The fast cleaner also records the retained image filename as `asset` |
| `regions` | Present when the page structure models read the page. Each region has a `kind`, a `bbox` and a `score`. A table region also has a `table` with `rows`, `cols` and `cells`; a cell has `row`, `col`, `bbox` and, where they apply, `rowspan`, `colspan`, `header`, `empty` and `words`. `words` lists the words of the cell by their index in the page's word list. It is present for a table taken from the careful reading of section 4.3 |
| `rules` | Straight line segments from the PDF and detected image grids |
| `fills` | Filled rectangles |
| `drawings` | Bounds of other drawings |
| `residue` | Present when `parse` drew the page to check it (section 5). It holds the area with marks that the text does not explain, or nothing when there are none |
| `links` | Each link: `rect`, and `uri` or `page` |
| `unopened` | True for a damaged page that PDFium could not open. Omitted otherwise |
| `text_chars`, `bad_chars` | Characters in the text layer, and how many could not be decoded |

`fonts` holds each font's `name` and whether it is `bold`, `italic` or `mono`. `outline` holds the bookmarks with `level`, `title`, `page` and, where the bookmark has one, the position `y`.

### 3.4 Table records

`librarian records FILE.layout.json [--expect-layout HASH] [--source PATH]` reads one completed parse report and writes `librarian-records-v1` JSON to standard output. `librarian records --schema` prints the schema. The optional check compares the lowercase BLAKE3 digest of the exact input bytes with the supplied value. Obtain the value from a trusted parse receipt. With an output directory, `parse --json` includes `source_blake3`, `markdown_blake3` and `layout_blake3` on each completed file line for the artifacts produced. A reused pair reports the saved digests and `already_parsed` is true. Save this receipt separately before sharing any files. The layout cannot contain its own digest. A different parse of the same file may have a different layout digest.

By default the report echoes the declared `source_blake3` and marks `source_verified` false. With `--source PATH`, the CLI streams the supplied file and requires its digest to match the declaration before emitting a report. A true flag means the bytes match. It cannot establish who generated a layout or how accurately it represents the page. Combine both checks when you have the receipt and the original.

The portable version 1 JSON request has an `action` object with `type` equal to `table_records`, the complete layout text in `layout_json` and the optional hash in `expect_layout`. Native and WebAssembly callers share the projection. Preserve the original line endings. The portable request limit applies before the layout limit.

The output can contain sensitive text, amounts and positions. Restrict access as for the input. The report retains page summaries. A cell address consists of the layout digest, page number, table element ID, zero-based row and zero-based column. Each cell appears once at its original anchor with its printed text, spans, geometry and available word references. Read the matching layout for the referenced words. Store the original layout alongside the report.

* `columns` gives each physical column its own position. The trimmed strings in `path` correspond to the addresses in `header_cells`. `inferred_cells` marks associations beyond a printed cell span supported by repeated leaf labels and parent positions or by a dedicated punctuation column. A stack of text above distinct fiscal periods can supply extra heading levels where numeric body rows support it. A short parenthesized footnote after a year remains in the printed label. Repeated measure names at the same offsets under two or more printed periods can supply a further header row. Header source is `layout`, `inferred` or `unknown`. Names can repeat. Use the addresses as keys.
* `records` keeps all rows. Header, section, data, total, note, blank and unresolved roles are suggestions. `section_rows` can point to a local section and its outer date. A subtotal closes the local section. Only a corroborated date panel can span that subtotal. `label_col` identifies a possible first-column label.
* `figures` supplies decimal strings for supported printed integers and numbers with one or two decimal places. A missing zero before the point is allowed. The original cell preserves printed precision. Values with extra places are left untyped. A decimal point and optional comma groups follow English usage. Parentheses and a leading minus denote negatives. A currency sign and parentheses may occupy adjacent cells under one leaf. `parts` lists the source columns, `col` holds the digits and `header` identifies the leaf. Check the printed units, locale, fiscal period, footnotes and scale in the source. The reader applies no multiplier. A dedicated column of closing parentheses can inherit the adjacent numeric heading when each printed parenthesis completes a signed value and all existing header anchors are a shared prefix. The report flags this as `inferred_suffix` and retains the parentheses in their source cells. A detached sign at the end of a row label leaves figures on that row untyped. An absent figure carries no numeric meaning.
* A repeated year series can identify a first-column period label. `inferred_period_label` flags this for review. Check the year against the printed stub, especially where a series crosses a page boundary.
* On consecutive pages with compatible native tables and an explicit continuation caption, `unit_source` can refer to a unit row on an earlier page. Inspect `continued_units` against the original. Look up that page and table element, then use the same physical column index to read the printed unit. `caption` and `current_caption` identify the caption elements in the layout. The local heading path still describes the current page. The projection withholds swap suggestions on linked continuations. Column residuals still describe local sums. No conversion takes place.
* `checks` covers some contiguous blocks of two or more data rows ending in a total. Each residual is the sum of the displayed amounts less the printed total, in hundredths of the printed unit. A unique same-row exchange between comparable year columns can yield a `possible_swap` hint. Rounding, omitted terms, mixed units and nested totals can also cause disagreements. Always check the original page. The reader never changes a value. A balanced check cannot establish transcription accuracy.
* `review` lists reasons for inspection. Inspect the original parse routing and all important amounts even when this list is empty. Sparse rows, repeated headers, units outside the table and cross-page continuations need particular care. Tables missed during parsing remain absent.

The reader rejects unsupported layout versions, inconsistent accounting counters, invalid table references, overlapping spans and exhausted budgets. Limits per report are 128 MiB of input, 500,000 combined row and column positions, 4,000,000 combined column spans and 8 MiB for expanded names including a 32-byte charge per association. Use a trusted digest for integrity. Structural checks alone cannot authenticate a layout.

#### Independent ledger evidence

Use `librarian records FILE.layout.json --check-bands [--expect-layout HASH]` on a PDF layout from `parse --words`. The portable action accepts `check_bands: true`. The additional pass uses the native words in an existing table, continuous vertical rules, a printed header, regularly spaced label baselines and single-word amounts. It requires at least four labels. Ambiguous slots and distant amounts stay unlinked. Missing tables, scans, broken rules, wrapped rows and compound values can leave a table without this evidence.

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

**Dates above grouped rows.** In `section_rows`, an outer date can precede a subgroup. The cell trace treats both links as inferred. Successive panels start with bold or italic headings, with consecutive years or the same month and day in consecutive years. An explicit `FY 2024` or `Fiscal Year 2024` heading can also qualify when a scan lacks font styling. The same prefix must recur with consecutive years. A dated label in the first column interrupts fiscal grouping even when a qualifier in a separate cell makes the row look like data. A competing year under an explicit fiscal heading raises `unresolved_row`. The panels must share at least two labels with numeric entries and the same final label. A blank, a note or an unresolved row inside a panel blocks the extension. Check `inferred_period_section` and compare the headings with the page.

**Currency placeholders.** A currency sign followed by an em dash in a cell with its own distinct heading stays in the source record. It contributes no figure. The report keeps `ambiguous_amount`, leaves that row out of arithmetic checks and can still address amounts under other headings. An isolated currency sign or an unowned delimiter can still withhold all the figures on that row.

**Reviewing a ruled table.** With `records --check-bands`, `band_frame_conflict` means the frame bounded by vertical rules and the table’s text includes a word center outside the table’s assignments. Check the original page for an omitted row, a detached sign or incidental overlap. Librarian withholds the extra band reading and leaves the extracted records and sums alone. This check cannot see missing tables or omissions outside that frame.

**Paired columns in a ruled table.** Two or more centered group labels can each cover the same two printed subheadings. The native reader keeps those parent spans when full-height rules, repeated headings and aligned numeric values establish the split. An empty strip stays empty. Dashes, ellipses and explicit absence codes such as `N/A` can occupy a known position. They supply no numeric evidence. Each entry must fit its row. An ambiguous label column or an amount split across parentheses prevents this split. If the positions disagree, the ordinary table reader still handles the page. Review the group and row labels before using a value.

Column paths index the shared headings from outer to inner. Word positions, heading indices and slots count from zero. Each row gives its label, any preceding lines on the label side in `lead_in`, and a slot for each column. A null slot has no assigned word. A marker records printed punctuation or a placeholder. Neither implies zero. A small preceding reference can appear under `raised_prefix`. Check it against the source along with signs, unit labels, dates, page breaks and repeated row names. Keep the result private.

The optional `band` object stores same-baseline observations. Each link has `label` and `header` arrays and a single `amount`. All entries are zero-based word indices in the source layout on the table's page. `unresolved` lists unlinked amount indices. `unpaired_labels` lists groups of label indices. `band_unpaired` and `band_disagrees` flag incomplete links and differences from the original associations. A disagreement can include a sign, value or column mismatch even when the words share a baseline. Inspect both readings. These observations establish spatial alignment, which can occur by coincidence. They leave `records` and `checks` intact. The extra check permits up to eight million combined visits to page words and rules, counted once per table.

## 4. Method

The parser has two stages. The first, in `crates/librarian-native/src/parse.rs`, reads the file through PDFium. The second, in `crates/librarian-core/src/layout/`, reconstructs the layout. The second stage performs no file access. It is compiled into the WebAssembly package, but no function of that package calls it yet.

### 4.1 Extraction

For each page the first stage records:

- every word, with its box, baseline, font, size, and whether it is drawn invisibly or rotated. Text that lies wholly outside its own clipping area is not shown on the page and counts as invisible. Slanted type is not taken for rotated text;
- every image position;
- every straight horizontal or vertical line segment, every filled rectangle, and the bounds of all other drawings, including those inside nested forms;
- every link;
- the number of characters that could not be decoded.

Positions are corrected for a page whose visible area is an offset or rotated window on its coordinate space. Words are separated where the file has no space characters but leaves a gap between letters. A word that its spacing broke into letters is joined again. This applies to a line or a typeface with many single letters, where the gaps inside words and between words fall into two clearly separate groups, or where the file has real space characters and the gaps between the letters are even. The joined text must look like ordinary words, a real space is never removed, and pieces divided by punctuation or an operator stay apart. A letter that stands more than one type size above or below the word before it begins a new word, so a word divided at the foot of a column is not joined to its remainder at the head of the next. A fraction slash between small, raised numerator digits and lowered denominator digits is transcribed as a fraction with a plain slash. A preceding whole number is separated by a space, as in `12 5/8`. The document's bookmarks are recorded.

**Forms and annotations.** The parser reads text drawn in printable field and annotation appearances. It flattens eligible appearances in memory. An empty or clipped drawing can leave an answer incomplete. It never completes that answer from the stored field value or a note body. A checkbox or radio mark needs an explicit appearance state. The parser skips hidden, nonprinting, password and NoExport controls when flattening. It can still read text printed on the page itself. A redaction annotation or an unreadable annotation survey stops general PDF parsing. Inspect a private Studio project in that case. Keep both Markdown and layout JSON private, since text and images can survive visual covers and no automatic check can certify redaction. Studio keeps an independent survey and does not flatten fields.

**Damaged pages.** A page that PDFium cannot open is kept as an empty page with a picture region over its whole area. It is reported for review, and the pages after it are read.

**Right-to-left text.** A PDF file places the letters of Arabic, Persian, Urdu and Hebrew where they are drawn, and often in an order other than the reading order. On a page that holds such letters, the lines concerned are rebuilt from the positions of the letters:

- Letters whose baselines agree form a line. Letters of a sloping script such as Nastaliq join the line they hang from.
- Pieces that belong to one drawn letter, such as a dot stored apart from its base, are joined. A letter drawn twice in the same place is read once. A ligature is written as its letters, in the order that the joining rules of the script allow. Vowel marks follow the letter that bears them.
- Words end at a space of the file or at a gap that is wide for the line. A space drawn on top of a letter does not end a word.
- Each line takes its direction from its own words, from the lines above and below it, and from the page. Numbers and passages in Latin letters keep their own order inside a line read from the right. In a line read from the left, only the right-to-left passages are rebuilt.
- Brackets and quotation marks are written as opening or closing by their place in the text, because files store them in either form.
- Between two letters that would join but are drawn apart, a zero-width non-joiner is written on a page that uses Persian or Urdu letters, or where the file has a space without width at that place.

A page on which a quarter or more of these words also hold letters of a more distant script, such as Devanagari or Chinese, has a font with a wrong mapping. Its lines are not rebuilt. PDF Studio keeps the order of the file.

**Fonts that the file does not contain.** PDFium replaces such a font by one of the computer's fonts or by an adjustable font of its own. The adjustable font keeps the shape last given to it. The parser sets it to one shape before each file, so that the result does not depend on the files read before.

**Scanned and mixed pages.** `parse --ocr`, the Parse form's local OCR option and the fast cleaner can read raster placements inside a PDF. Selectable text elsewhere on the same page is retained. The parser clips placements to the displayed page and joins touching tiles. It considers placements at least 14 points wide and high that cover at least 0.15 percent of the page after joining. It renders each candidate page once at about 200 dpi, with target width 900–2,600 pixels and maximum height 4,200 pixels. Each region is cropped from that rendering in displayed page coordinates.

| Request | Engine |
| --- | --- |
| `parse --ocr`, the Parse form, and the fast pipeline with `processing.ocr` set to `paddle` | The bundled OCR engine when it is installed, otherwise Tesseract when it is installed |
| The fast pipeline with `processing.ocr` set to `tesseract` | Tesseract |

With no engine found, the step is left out; `parse` and the form say so in one line. The Tesseract language is `processing.ocr_language` of the configuration, or `en` when `parse` finds no configuration. Tesseract uses automatic page segmentation and has 180 seconds per region. Each Tesseract process runs on one thread, so that several can run at once without delaying each other.

Crossing horizontal and vertical grid lines are removed from the OCR input and supplied to the table reconstruction. The source crop retains the lines. A visible native reading takes precedence at the same position. Matching a phrase can compensate for a shifted OCR box. A conflicting invisible reading can survive in the positioned words as an excluded alternative. The page then requires review. Additional words are added to the page with the origin `ocr` and the engine's score as their confidence. A word that ends its line with a hyphen is marked as a line-end hyphen. The second stage then treats these words like any others, except that text read inside a picture on a page of native text does not become a heading. An engine that fails on a page fails the file. A page that the PDF engine cannot draw keeps the text stored in the file and is read neither by OCR nor by the models.

The bundled engine works in these steps:

1. **Straightening.** When one image, or adjoining images together, cover at least 80 percent of a page that holds little visible native text, the tilt of its lines is measured, up to 8 degrees. A tilt of at least 0.12 degrees that sharpens the lines of text is removed before reading. The positions of the words then refer to the straightened page. The retained crop is the original.
2. **Lines.** The detector finds the lines of text and their outlines. A page with small lines is examined a second time at twice the size.
3. **Direction.** Up to five long lines are read in both directions to decide whether the page stands upright, upside down or on its side. When neither direction reads well, the installed script models read the same lines and the clearest reading decides.
4. **Reading.** A small, quick model reads every line. A line it reads with a score below 0.9 is read again by the larger model, and the better reading is kept.
5. **Scripts.** When at least a quarter of the text on a page is read with a score below 0.85, five lines are tried with the larger model and with each installed script model. A script model that leads by at least 0.06 reads the doubtful lines again. The model that last succeeded is tried first. The step is repeated for the lines that remain doubtful, so that a page can hold more than one script. Words of right-to-left scripts are written in reading order.
6. **Spaces.** A space that the model leaves out is restored where the white gap between two letters is as wide as the word gaps of the same line.
7. **Boxes.** Each word receives the box of its ink. Size and baseline are derived from the letters it holds. A Chinese numeral one that the model reads between two digits is written as a hyphen.

Tesseract supplies a word box for size and stroke measurements. A separate line-height box supports matching with native words.

**Trace a saved cell.** Use `librarian studio trace-cell PROJECT --revision REV --page PAGE --block ID --row R --col C` to inspect a single table in a Studio project. Read `REV` from `version.revision` and `ID` from the table block in `studio inspect`. Pages start at one. Rows and columns start at zero. For a merged cell, use its upper-left address. The private JSON contains the saved text, source boxes, possible row label, section rows and local headings. A sign and its digits may occupy separate cells. Edits can change these associations. Check the source before relying on a value. The command leaves the project unchanged.

**Measures beside year series.** Under a Year heading, a bold series name and an italic measure in parentheses can occupy several rows in the first column. For consecutive years, `records` can link each data row to those printed rows in `section_rows`. The table then carries `inferred_period_section` for review. Read the linked cells in order. The original cells retain any footnote.

Under a right-aligned heading, a row label followed by at least two distinct years can identify a header even without a spanning cell. For this inference, each printed year must carry a single letter in parentheses. Two numeric body rows must follow within the next 16 rows. The column path retains the printed note.

**Reading account balances.** Two labels with a shared left edge can have their amounts in opposite columns. The reader separates them when each label has an amount on its own printed line and leaves the other side empty. Horizontal rules can separate a pair of totals from the previous row. A margin heading beyond a page divider stays in the surrounding text when the table rules stop at the divider.

**Word order inside a table line.** When dividing a line at column gaps, the reader checks that every part contains words in source order. If two gaps point to the same word or the positions run backwards, it leaves the line intact for the rest of the table analysis.

**Consecutive statements.** Librarian checks a proposed grid against visible native text. It can keep separate schedules with distinct headings and different column counts only if they account for exactly the same words. A missing column heading can also be separated from its neighbor when every body cell agrees and the printed amounts support both headings. Some financial statements share column positions across consecutive tables. Librarian can separate them when the page shows a new set of headings between rows of amounts. It also checks for short underlines that cross wider tables and for titles or notes inside a detected grid. If part of a stacked heading has lost its row boundary, the reader uses an intact group of matching labels and the positions of the amounts below. The words in the repaired heading come from the original group. Check the split and the heading paths against the page before using a figure.

**Tabular digits.** A visible native word can contain a painted digit that its PDF maps to punctuation or an unreadable character. For a supported embedded CFF font, Librarian checks all ten named digits against their tabular variants. A reading needs a matching outline and a unique digit at the measured bounds. The parser leaves ambiguous cases alone. With `--words`, `tabular_digits` on the word lists the corrected UTF-8 byte offset (`byte`), PDFium character `index` on that page, original Unicode scalar as an integer (`original`), proposed digit (`value`), page rectangle (`bbox`) and font digest (`font_blake3`). Studio groups these positions in a `tabular_digits` finding. This local check needs neither OCR nor a model. Inspect the printed values before relying on them.

The reader captures the word and insertion byte after deciding whether a space, line break or change in visibility starts a new word. A skipped PDF character or a supplementary character can otherwise change which of two identical symbols receives a digit. The reported byte addresses the corrected UTF-8 word. The source index continues to address the original PDF text layer.

**Fast parsing and selective OCR.** The command `librarian parse` checks visible strokes on qualifying searchable scans. A hidden text layer supplies the words. Stroke measurements on that layer use half a pixel of edge allowance and require a stronger change in stroke weight for bold text. The parser can recover bold, italic, underline, strikeout and highlight marks. It keeps the original words, positions, source font indices and visibility flags. With `--words`, an optional `ink_font` index identifies a face inferred from the image. This step uses PDFium and needs no OCR installation. A scan without a text layer still needs OCR.

In the terminal, press **a** on Home, then open **Local OCR**. The choices are **Off**, **Standard**, **Selective**, **Multilingual** and **Careful**. The saved form remembers the choice. A saved check mark from an earlier version means **Standard**. Press Esc in the picker to keep the old choice. With missing engines, **Stay offline and return to Parse** is selected first. Only **Download engine files and continue** requests installation. Prepare the vision files for **Careful** separately. It also needs a local `llama-server`. **Multilingual** requires Paddle, Tesseract, `osd` and a supported language pack.

Use `librarian parse scans.pdf --ocr=selective` for a mix of typed pages and scans. This command-line option uses the same local reader as `--ocr`. It checks the existing text coverage before reading large raster regions. On text-rich pages it generally skips small images. When reading a large scan, it also checks for a separate, aligned strip above or below it that lacks text coverage. This can recover a letterhead or contact details. A skipped image can still carry text and remain in the review queue. Use `--ocr` for exhaustive raster reading. Use a fresh output folder for comparisons across builds.

For search or speech, use `librarian parse input.pdf --link-labels -o out --create-output`. Markdown keeps visible link labels, printed addresses and inline emphasis. Link destinations remain in the layout JSON. Omit this flag for clickable Markdown. The regular styled export keeps separately detected underlines on all or part of a link label. A destination alone never adds an underline. The label-only projection omits those link underlines. The flag has no further effect on plain text.

The fast layout pass checks OCR blocks in cased scripts with the existing heading classifier. Clear numbered headings and large display titles have separate protection. Text in uncased scripts keeps the existing layout rules. In English OCR prose, two nearby fragments can form one word when their placement, style and dictionary evidence support the join. The original boxes remain separate in the word map.

**Terminal block editor.** On macOS and Linux, entering Blocks checks that the selected folder and block map still match the open project. If an image action detects a changed revision, a replaced project or an incomplete publication check, Studio reports it and tries to reload without repeating the action. Edits change project history and leave the PDF untouched. After a successful save, undo or redo, the terminal block editor displays the committed revision directly. If another operator saves after you, your next change stops on a stale revision and the editor reopens the project. Check the reopened text before trying again.

**Clipped chart text.** On the single-page reading path, Librarian can retry a group of up to eight direct text objects when the group, its children and the printed characters lie entirely outside the group’s own clip. It checks the page before, during and after omission, then requires independently visible ink for each retained nonspace character in a Form. An ambiguous result still stops the reading. This retry never authorizes edits to a Studio project.

**Index continuations.** Within a column with an established subentry indent, a deeper hanging line can finish a long entry that lacks a reference. A complete entry or a cross-reference keeps its boundary. The original word addresses stay in reading order.

**Page frames.** When a shallow divided header sits above a single region of running text, a border can look like a two-row grid. Librarian leaves the body with the paragraph and list readers when multiple text regions and full lines agree. A competing table or form region keeps the grid eligible.

**Revision checks.** Librarian keeps a split only if its normal line reader confirms an underline on one side and a strike on the other in the expected order. When some pairs are ambiguous, Librarian restores their original words and checks the remaining splits together a second time. If any of those checks fail, it restores the original page. Each accepted piece keeps its own range of original characters for subsequent checks.

**Printed revisions.** During PDF parsing, when a deletion touches an insertion inside a word, Librarian can separate the two at a measured glyph boundary. It requires a meeting underline and strike, matching native characters and distinct ink on each side. Both printed strings stay in reading order. This does not accept the revision or change the original Studio map.

**Native glyph measurements.** When a character needs more than one style check, the parser reuses its measured transform and paint mode. It checks the next character independently, including its clipping path.

**OCR lines and spaces.** An upright OCR line can contain words with different ink heights and no measured baseline. For reading order, the parser can fit a common baseline to nearby words on the same observed line. It checks their alignment and spacing and stops at vertical rules. Existing measured baselines and the original word boxes stay intact. The parser uses the original observations when deciding whether to join parts of a word. In OCR prose a short initial fragment can use another visible occurrence of the whole word. A lone lower-case letter before a dictionary word can also use both surrounding spaces on the same line if each space is distinctly wider than the suspected break. A turn of the page alone cannot trigger the fit.

**Rejected OCR strips.** A Paddle reading can return words and also reject empty or low-scoring strips. In a retained raster placement, `rejected_strips` gives their bounds on the original page. If the parser deskewed a scan, it maps each box back to the displayed crop and clips it to the visible area. An empty list means this reading rejected no strips. A missing field means this evidence is unavailable. The boxes can include decorations. A detector can also miss text. The parser keeps the placement status, stores no rejected text and adds no words or separate placements for these boxes. Focused word probes and readings replaced by another engine omit the field. Cached Paddle readings use a separate key for this evidence. Existing projects remain readable and keep their old observations. Accepted whole-page OCR for an undecodable font stores the same evidence under `recovery_rejected_strips` on the page. A layout warning counts undecodable word boxes with no substantial overlap and those with only weak OCR. An overlap must cover at least half the smaller rectangle. A confidence below 0.75 counts as weak. Neither an overlap nor a high confidence establishes transcription accuracy.

**Printed hyphens.** OCR can report a hyphen at a line break inside a file reference, a compound name or a model number. Reading uses the next fragment and evidence elsewhere in the document to decide whether the mark belongs to the text. A line break alone cannot establish the spelling of a name. Check critical identifiers against the page.

**Numbered sections.** A numbered list label can continue a section sequence on the same page. Two consecutive labels must have similar type, position and indentation. Each must introduce its own longer paragraph. One must already be a heading. A list of short consecutive entries does not qualify.

**Section weight.** Heading rank accounts for bold, italic or underlined type across the title after a plain section marker. The marker and the original emphasis ranges stay in the block. A short unnumbered heading in capitals that ends with a colon keeps its capital-letter rank when the next two headings on that page use the same numbering style.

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

The batch distinguishes an absent optional reader from an invalid installation. It rechecks measured inputs before a worker prepares an image or PDF and before accepting a batch of new or reused results. Precise file identity and change times can avoid repeated hashing. If the reader selection or bytes change, parsing stops. Keep the kit fixed for the run. Restore it or finish installing it, then repeat the command. Earlier published pairs stay in place. These checks compare observations at discrete times.

**Side-by-side benefits.** A provider group can contain a centered cost share and a separate benefit amount. A repeated subheading beside it, printed dividers and independent alignment in several records can support that split. Each word stays in one field. The group label spans both fields. A short emphasized label gets its own row when matching peers, indentation and the baseline of the amounts support that reading.

**Assumptions beside a projection.** A narrow box beside a financial schedule can give unlabeled rates for some of the years. The reader checks the frame, heading and positions of every value against the neighboring periods. When they match, the group title spans the rate columns and years without printed rates stay empty. A panel without that support stays separate. The printed period keeps its own column when a separate caption shares a line with it, the margin repeats on subtotal lines and the periods consistently align beneath their heading. Each subtotal must cross the gap between the caption and the period. Those subtotals keep a single label spanning both columns.

**Pastel highlights on a scan.** If a PDF paints a highlight over scanned text, Studio checks the rendered colour, visible ink and word coverage across that strip. It can attach a mark to OCR words without changing the original, replacing native formatting or rendering the page again.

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

Use `librarian parse scans.pdf --ocr=multilingual` to check uncertain readings with local script specialists. Install the bundled Paddle reader, Tesseract on PATH, its `osd` data and at least one supported language pack. The parser uses local files only. It can try up to two language packs on an uncertain upright region, so an additional pass can take several seconds. A script guess requires supporting text, word confidence and page coverage. The check rejects severe over-segmentation and loss of high-confidence ASCII digit sequences of at least three digits. A proposed word with three or more ASCII digits also needs a matching reading at that location. If the original confidently read a single Latin word in that box, Librarian keeps the word. Otherwise an unmatched number disqualifies the alternative reading. A failed check keeps the Paddle reading. Mixed languages, short labels and degraded pages still need review. The option is command-line only. Use a new output directory whenever the installed engines or packs change.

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

**Careful reading.** `parse --ocr=careful` adds a third reader to step 4, for scans that are hard to read. It is a vision model, LightOnOCR 3 with 0.8 billion parameters, which runs on this computer in the `llama-server` program of llama.cpp. It can restore a line that the recognizers read badly, and it can also write fluent text that is not on the page. Its text is therefore a proposal, which the recognizer checks.

1. **Which lines.** A line is doubtful when its score is below 0.9, or when a word of three or more letters holds a letter with a score below 0.4. Lines shorter than twice their height are left out. The doubtful lines of a page are read in order of their score, best first. After at least 12 lines, the reader stops when fewer than one in six supplied any accepted word.
2. **Reading.** Four lines at a time are cut from the page, set below each other on one image and read together. A truncated answer yields no candidates. Supported signs can become printable symbols. A line containing an unsupported formula command, such as a fraction that would lose its bar, is withheld. A rejected multiline display can also withhold following lines through its closing marker.
3. **Matching.** Each line of the answer is assigned to the strip that supports it best, in order. A line that the model left out or added does not move the others.
4. **Check.** The recognizer that read the line gives a probability for every letter at every place of the strip. The proposed text is laid over these probabilities along the best path. Its evidence is the mean of the logarithms along the path per letter. A line with an evidence of -2 or less is refused and keeps its earlier reading.
5. **Words.** A word needs mean log evidence above −2. A proposed addition in a gap needs a score of at least 0.9 at every glyph. A replacement must cover one complete earlier word. The recognizer keeps omitted words and ambiguous matches, including proposals crossing word boundaries. The earlier word remains when every glyph scored at least 0.97. Each earlier letter at 0.4 or higher, and every digit or sign, needs its own aligned candidate position. A change to a letter requires stronger support and an earlier score below 0.9. Letters below 0.4 can realign. A change to a digit or sign requires an earlier score below 0.4 and new support of at least 0.9.
6. **Confidence.** A proposed digit or sign with a score below 0.4 disqualifies its word. A digit or sign without an identical aligned glyph needs at least 0.9, even inside a replacement word. An accepted word has confidence exp(evidence / 4), capped by its weakest digit or sign. Accepted words carry `reread` with the words option. Retained words keep their earlier glyph scores. These checks can miss real corrections or retain incorrect OCR. Compare important values with the source image.

One server is started for a run and is shared by the workers and by the careful reading of tables in section 4.3. It listens on a private Unix socket, has no network function and ends with the run. A server that stops is started again at the same address, and the request in hand is sent once more. A server that stops three times in succession within 20 seconds of its start is given up. A file for which the server does not answer fails with that reason. The option is available on macOS and Linux.

**Levelling.** The words the engine read as one line are placed on one baseline. The slope of the lines is measured across the page, and the remaining bend of a warped or unevenly fed sheet is taken out of the positions, so that parts of one row meet at the same height. When a scan carries invisible text from an earlier OCR, the words read from the image take their position from the image. An invisible word confirmed by the reading takes that position too.

Bold and italic type in the image are measured. The width of the strokes is compared with the lightest common stroke of the page at a similar size, and neighbouring words of a line support each other. Italic type is found from the slant that aligns the strokes. Lines drawn under or through a word mark it as underlined or struck out.

**Text without a usable mapping.** Some files map the letters of a font to wrong or private characters. The parser recognizes such a font by the characters it yields: more than one in seven has no meaning, or many words lack vowels and hold symbols between letters. With local OCR, a font whose words look unusual is also tested. Such words hold symbols between their letters, change case within the word, lack vowels, or belong to a script that PDF files often store incorrectly, such as Arabic, Devanagari or Thai. Up to eight of its longest passages are cut from the rendered page, read by the OCR engine and compared with the text in the file. The font is taken as wrong when less than half of the characters agree, or less than four fifths when the reading has a score of at least 0.8. A passage that the engine reads in a different script than the file declares does not count. With local OCR, a page is read from its rendering when at least 12 letters or digits come from such a font, or when more than 2 percent of its characters, and at least 12, cannot be decoded. The page is also read when at least three signs inside its lines, such as a minus sign, cannot be decoded. The original words are kept as `undecodable`. When the reading yields less than a third as many words, it is discarded and the original words stay.

Some mathematical fonts store `=`, `+`, `(`, `)` and `[` as `¼`, `þ`, `ð`, `Þ` and `½`. When a document has such a font, these signs are restored without OCR. A document that spells words with `þ` or `ð` is left as it is.

**Text drawn as shapes and images in slices.** With local OCR, groups of letter-sized shapes that stand in lines are read from the rendering like an image. A line read from shapes is kept only when its letters vary and its score is high enough for its length, and when at least one line of the region is certain, so that ornaments and icons are not taken for text. A reading that overlaps printed text is dropped. A single filled shape is also read when it is at least 2.5 times as wide as it is high and holds at least four outlines, as a title drawn in one piece does. A page that is stored as more than 5,000 image slices is read as one image.

**Styles in the file.** Weight and slope come from the font's name and description and from the outlines of its letters: a font is also bold when its strokes are wide for its size, or clearly wider than those of the main font of the same family. Raised and lowered characters are recorded as superscript and subscript. A thin line under or through a word, a coloured band behind it and the markup annotations of the file give underline, strikeout and highlight. Underlined links are not marked as underlined.

### 4.2 Reconstruction

The second stage applies the following steps. Most thresholds are proportions of a quantity measured on the document, such as its body type size or its line pitch, or of the page. A few are fixed lengths in points or fixed counts: for example, an image smaller than 14 points on a side is ignored, and a rule is at most 1.5 points thick. No threshold refers to a particular test document.

Some decisions are made by decision trees that were fitted to pages marked by people. They are part of the program, in `crates/librarian-core/src/layout/trees/`, and take 1.0 MB. Each takes 30 to 128 measured properties, such as gaps, alignment, type size, weight, neighbours and rules, and returns a value between 0 and 1. They compare and add numbers and use no model runtime, so the same page gives the same result on every run. They are not used for text read by OCR, nor on a page read by the page structure models of section 4.3, where the models decide.

| Decision | Fitted to |
| --- | --- |
| Whether a block is a heading | DocLayNet |
| Whether a piece of a line belongs to a table; asked twice, the second time with the first answers for the pieces around it | DocLayNet |
| Whether two neighbours on a line belong to the same table | DocLayNet, FinTabNet |
| Whether the next line belongs to the table above it | DocLayNet, FinTabNet, and pairs of FinTabNet and PubTables-v2 tables placed one under the other |
| Whether a gap inside a table separates two columns | FinTabNet, PubTables-v2 |
| Whether a line continues the row above it | FinTabNet, PubTables-v2 |
| Whether a line is part of the column header | FinTabNet, PubTables-v2 |

The sources are named in `THIRD_PARTY.md`. The FinTabNet reports of 21 companies whose documents occur in the collections of section 7 were left out.

1. **Measurement.** The body type size, the usual line pitch, the vocabulary, and whether the document breaks words at line ends are determined.
2. **Text outside the reading flow.** Words outside the page box and invisible words are set aside as hidden. Sideways words of the text layer, and those that local OCR read with a score of at least 0.9, are laid out in their own direction. Beside the left or right edge of the body text they are recorded as page furniture, elsewhere they become blocks of their own. Rotated words within two type sizes of a figure, and words rotated by other angles, are set aside as hidden. Rotated words inside a ruled table are cell content and are kept. For an image-bearing page with at least eight embedded words and at least four fifths invisible, the parser can read hidden words centered on an image as an embedded OCR layer. The layer's quality is unknown. The parser can also exclude pale text when a bounded raster check finds the place of the word and most of the band around it blank and near-white. Drawn lines that cross the whole place are left out of the check. This raises a review flag. The check covers a subset of invisible text techniques. Elements containing words added by local OCR are marked `ocr`. A partial invisible word layer confirmed by OCR at the same position stays in reading order.
3. **Pictures.** Images are grouped into picture regions. An image covering 60 percent or more of the page is recorded as a background picture. A cluster of type much smaller than body size is taken as the content of an illustration. Groups of drawings form vector figures. A single shape that encloses running text is a panel or frame, not a figure, and is ignored. A line of text is never divided by the edge of a figure. A drawing whose edge mostly crosses running lines, such as a watermark, is ignored.
4. **Captions.** A line that begins with "Figure" or "Table" (or "Fig", "Abbildung", "Abb", "Tabelle", "Tab") and a number is a caption anchor. A ruled grid smaller than a quarter of the page whose nearest caption, within six body sizes above or below, is a figure caption is treated as a picture.
5. **Ruled tables.** Line segments are merged into strokes. Where borders are drawn one cell at a time, the points at which they break mark the cell corners. Borders that break at the same position are joined into one grid when a drawn line crosses both or when their extents agree without evidence of separate frames. A rule ending at one boundary and restarting at another can separate two tables with identical columns. Aligned printed rules above and below can establish the width of a unit row whose breaks occur only in the value columns. Borders that run past the last drawn line to a common end close a row. A partial horizontal rule where new column borders begin defines the width of a group heading. Breaks in adjacent vertical borders leave the neighbouring cells spanning both header rows. Cells not separated by a line are merged. Tables with horizontal rules only take their columns from the text. A band with drawn column borders can contain several records. A repeated numeric baseline shared by a second compact column establishes a row when the other words align. A group label with no measurement can take its own row when dotted leaders on other labels line up with repeated numeric tracks. Wrapped headings and spanning cells keep their original structure. Conflicting alignments are reported for review. On a page where the decision trees apply, a grid whose words do not look like a table is dropped. A single band between horizontal rules with a nearby numbered table caption remains eligible for the alignment check, which can recover a form with a blank response column. A grid gives way to the table found from the text (step 6) when that table holds more words. A grid with horizontal rules only gives way when the tables found from the text hold nine tenths of its words. A grid whose cells each hold several values one above the other also gives way. A grid whose lines of text mostly run across its full width is ruled writing paper and is read as paragraphs. A second header band with an empty row-label cell and parenthesized measurement units qualifies the column labels above it. A group heading can span product columns. The parser keeps the bold names beneath it as column headers when they occupy individual columns and the next row uses regular-weight type for its values.
6. **Tables found from the text.** On a page where the decision trees apply, each line is cut into pieces at its wide gaps, and the pieces that look like parts of a table are gathered into fields, line by line. A piece that lies inside the area of one field belongs to that field. The columns of a field are the white gaps that run through its lines. Lines that continue a row are joined to it, the lines of the column header are marked, and a header that stands over several columns spans them. A header includes a narrow column when the label or its underline covers the centre of that column. Beside stacked group headings, a single label in the first column with blank header cells above and below spans the header rows. Where the lines of a header are repeated word for word further down, a new table begins; where they are repeated side by side, the tables are separated. A list of titles beside page numbers is not taken for a table. A field is used only when the finished table holds each of its words once; otherwise it is left to the next step.
7. **Regions.** The remaining words are divided by vertical bands of white space. Each band is classified. If the text on both sides reads as prose, the band separates columns. If the lines on both sides align row for row, the region is a table. Lines that align by chance do not make a table: when entries on one side begin beside the wrapped lines of entries on the other, the band separates columns. Otherwise the band is ignored. A picture beside text separates columns when the band is wide or at least eight lines on each side keep to it. A column of bullets beside its text, and a list of titles beside page numbers, are not tables. Text set in widely different sizes within one column is not a table. When one side holds short worded labels that open beside the paragraphs of the other, as the side headings of a contract do, each label is placed before the paragraph it names. A label that ends with a colon, or that names one short entry, is written on the line of its value. The colon may stand at the start of the value instead. A label centred beside several lines is placed before the first of them. A picture among the paragraphs does not prevent this when there are at least four labels.
8. **Blocks.** Within a column, lines are grouped into blocks by spacing, indentation, type size and weight, and list markers. A line that ends well before the edge of its column, where the first word of the next line would have fitted, ends there on purpose when most lines of the group do the same, as in an address, a verse or the head of a letter; the next line then begins a block of its own. A block is first taken for a heading when it is larger or heavier than body text, or numbered as a section, and is short. A bold question may be longer. On a page where the decision trees apply, they then decide which blocks are headings. The line directly above a list of contents is a heading, and so is a line such as "CHAPTER 7" or "PART I" directly above a heading. A number that stands alone above a heading is joined to it. A list of names with reference marks, a line that consists mainly of a long number, and consecutive lines of the form "label: value" are not headings. A block opening with a list marker is a list item. Small type low on the page that opens with a reference mark is a footnote. A monospaced block is code, unless the font serves mainly for letters outside the basic Latin alphabet, in which case it is a substitute font.
9. **Line ends and hyphens.** Lines are joined with a space. No space is inserted between two characters of scripts that are written without spaces, such as Chinese, Japanese and Thai. Within a line, Chinese, Japanese and Korean characters that are spread by less than 0.6 of the type size are joined into one word. No space is inserted inside a linked address that the file's link target shows to be one word. For a word that ends a line with a hyphen, the cases are taken in this order. A soft hyphen is removed. The hyphen is kept when the next line begins with a capital or with a character that is not a letter. It is removed when the joined form occurs elsewhere in the document. It is kept when the hyphenated form occurs elsewhere in the document. In a document whose distinct words are for at least one half in the English spelling lists or regular forms of their entries, it is removed when the joined form is such a word, and kept when both parts are such words of at least three letters each, or four where the first part begins with a capital. Otherwise it is kept only if the document does not divide words at line ends. In a sample of 1,637 files, 5,500 divided words of English documents had their answer elsewhere in the same document: the joined form was in the lists for 3,652 of them, of which 3,650 were single words. No space is written between a word and a closing comma, semicolon, full stop or parenthesis that is set apart only because its type differs, as after a raised number.
10. **Page furniture.** Text in the top or bottom margin that recurs across pages is a header or footer. A number that advances with the page is a page number. Line numbers in the margin, as on pleadings and transcripts, are taken out of the text and recorded as one furniture element. They must stand at an even pitch beside the text and count by one, with at least 15 numbers, or by five, with at least five. Numbers inside a region that the layout model reads as a table are left in the table.
11. **Bookmarks.** A block whose text matches a bookmark on its page is a heading at the bookmark's level. Where a document has at least eight such headings and its bookmarks have more than one level, a line that typography alone made a heading is returned to a paragraph if it is of body size, smaller than every bookmarked heading, not numbered as a section, and named by no bookmark.
12. **Heading levels and title.** The first estimate assigns the same level to headings with the same style. The styles are ranked by type size, then by a division word such as "Part" or "Item" in the order in which these words first appear, then by the kind of number in the order of first appearance, the depth of a decimal number, capitals, bold type, italic type and underlining. Sizes within 4 percent of each other count as one, or within 14 percent for text read by OCR. Each style takes the level below the style ranked above it, to a limit of 6. A style that holds bookmarked headings takes their level. In a document of four or more pages a style used once does not lower the styles ranked below it. In a document of two or more pages, a heading on page 1 or 2 in the largest heading size, at least 1.5 times body size and used at most twice, is the title. A one-page document has no title element.
13. **Continuation.** A paragraph or list item of at least 40 characters that ends without closing punctuation at the foot of a column or page is marked as continuing in the next paragraph, when the two are of the same type size and either the second begins with a lower-case letter or the first ends with a comma or a hyphen. A table whose columns match the table that opens the next page is marked as continuing.

#### Checks against neighboring blocks

The parser can retain a weak table label on the same line as a strong candidate. Weak numeric cells and rows without a strong candidate need matching left edges, centers or right edges on two nearby lines. Bands on the same baseline have zero intervening lines. For an uncaptioned grid of horizontal rules the parser checks for text crossing a narrow strip and for a competing table with aligned columns before assigning words to the grid.

A separate row of year labels inside a statement can start a second table. The labels must repeat the start of the first header. The parser checks both layouts, their column counts and their word coverage before splitting. A centered label in the left column can span several rows beside grouped column headings. For an inferred header, the parser checks for a row of amounts and for up to two lines of labels followed by two numeric records. A cell spanning the proposed boundary prevents the adjustment.

Spacing, type size, indentation and a following list restart can identify a heading between blocks. On a single page, a smaller first subsection can identify a numbered section title in the top margin. A sequence of matching section numbers can place a subsection below its parent even if it uses larger type. A level taken from a bookmark is retained.

### 4.3 Page structure models

`parse --structure` adds two models that run on the processor of the computer. They see an image of the page and return positions. They supply no text.

| Model | Returns |
| --- | --- |
| Heron page layout model | Regions of the page with a kind and a score: title, section header, text, list item, table, picture, caption, footnote, formula, code, form, page header, page footer and others. Regions scoring below 0.5 are dropped. The weights are stored in 8 bits. The runtime is set to give the same result on processors with and without 8-bit dot products |
| TableFormer | For the image of one table, the grid of rows and columns, the merged cells, the header cells and a box for each cell |

The page is first reconstructed without the models (section 4.2). `routed` then selects the pages on which it found a table or an image; `all` selects every page. A selected page is rendered, read by the models and reconstructed again with the regions as evidence.

1. **Table boxes.** The box of a table grows to hold the words it cuts. It takes in lines directly above that carry column names and lines directly below that carry further values. A table of figures that the first reconstruction found and the layout model did not mark is also read by the table model.
2. **Drawn grids and the table model.** A drawn grid is kept unless the table model describes the same place better: the grid leaves out words that the model's table holds, holds many words outside it, has no vertical lines, or packs several values into a cell. A table recognized only from white space is replaced by the model's table, or dropped where the models see no table, unless it consists mainly of figures. Numbers in its first column alone do not count, and a place that the layout model reads as list items is not a table. A table region is ignored when more certain text regions fill the same place, as in a list of references.
3. **Cells.** Words are placed in the cells by position. The boundaries of the model's columns move to the nearest white space and those of its rows to the nearest drawn line. A currency sign stays with its number. A row that holds several values one above the other, and a column that holds two separate columns of values, are divided. A column of text with occasional numbers standing apart in front of it is divided as well. Rows of amounts are not header rows.
4. **Long and adjacent tables.** Tables printed side by side under the same column names are read one by one when a clear band that no line crosses divides them, and either each has its own title or the lines under their headings stop at the band. Otherwise they are taken for one table that continues in a second half. A table of more than 40 lines is first read whole. If the model reports more than 32 rows, or reaches its limit of cells, the table is read in slices of up to 28 lines, cut at the widest gaps between lines. The slices are joined by the positions of their columns. A column that is blank in one slice keeps its place.
5. **Text.** The regions decide where paragraphs begin, which lines are headings, captions, footnotes and list items, whether a white band separates columns, and where pictures lie. A numbered line in a heading region is a heading. A short bold line with a section number stays a heading in a list region when the block after it is not another such line.
6. **Reading order.** When the regions show that the text of two columns was merged, or that one column was entered before another was finished, the text is regrouped by region. A region follows those above it in its own column and those of the columns to its left, unless a wide block between them divides the page. This applies only where the regions cover at least four fifths of the words.

The structure decoder of TableFormer runs in Rust and predicts several cells at a time from the rows already read; the predictions are checked and the result is the same as reading cell by cell. A table with a slice for which the model reaches its limit of cells without an end is left to section 4.2.

**Careful reading of tables.** `parse --structure=careful` runs the same structure pass as `all`. It asks the local vision service for a second opinion on eligible tables. The following checks apply to a provisional reconstruction. The original reconstruction supplies the exported text and tables. Review metadata records the outcome.

1. **What the model sees.** For each table region a strip of the full width of the page is cut, from 36 points above the region to 24 points below it. Strips that touch are joined. The page is drawn with 2048 pixels on its longer side. A strip with more than 700 words is not read, because the answer would exceed the limit of the model.
2. **Matching.** The words of the answer are matched with the words on the page. Sequences that occur once on both sides are matched first. They give the position of the rows and columns, by which repeated words are then assigned. Both heading and body evidence contribute to column bounds. The final layout can assign extra words by position. A numeric word with no match inside the matched area vetoes a proposal.
3. **Conditions.** At least 90 percent of normalized source token characters in the bounding box of matched words must belong to matched word IDs, excluding leader dots. At least 60 percent of proposed tokens must have a match. At most 3 percent of filled cells may stray from their fitted columns. The whole strip is also tried when the proposed area fails. A single complete HTML table without coordinates uses the strip. An unfinished stream is discarded. A proposed grid is limited to 40,000 slots.
4. **Printed lines.** Cells whose words stand on one printed line are put in one row, and a header is put in the row on which it is printed, unless ruled lines enclose it over several rows. A header that the model put beside its columns is moved over them.
5. **Trial placement.** The reader rejects an unsupported numeric token, conflicting cell assignments for one source word, and contradictory left-to-right and right-to-left order across comparable cells in a numeric table. These checks allow consistent right-to-left ordering. Before regrouping printed lines, it rejects vertically reversed numeric cells in one column and widely separated numeric tokens assigned to the same cell on one line. Two proposals cannot claim the same word. Before replacing any overlapping regions in a strip, every displaced table must retain all its readable numeric word IDs. At least 90 percent of its readable words, excluding leaders, must fall inside the new boxes or have their tokens in the answer outside tables. A veto preserves every original in that strip. The region score for an accepted reading records character coverage. It gives no probability of correctness.

6. **Grouped headings.** When exactly one earlier table overlaps the proposal and both grids have equal dimensions, an earlier single-row group heading may recover its horizontal span. This requires the same occupied header anchor in its earlier bounds, explicit empty cells to its right and body support under each column. The check preserves every occupied anchor.
7. **Agreement.** Numeric rows require overlapping vertical extents on ordinary cells and consistent column dividers in either direction. A provisional reconstruction must keep every claimed word's row, column and spans. Compare its tables in order with the initial reconstruction, including dimensions, cell positions, spans, header flags, word IDs and text. The comparison ignores cell rectangles and inline styling. An accounting error stops the parse.
8. **Review.** Candidate pages receive at least the review tier. The page reason distinguishes matching tables, disagreement and an unavailable confirmation. A match describes the tables on the page after all placement checks. Some individual strips may have been skipped. All cases retain the original reconstruction. Whole-page review covers any other regions too. Higher tiers and existing warnings remain in force. A table missed by both paths can escape detection. Both readings can share the same error.

### 4.4 Other formats

The parser reads these files with its own code. It starts no other program and contacts no service, and it does not fetch pictures, style sheets or other parts that a file refers to by address.

**Pages.** A PowerPoint slide, a sheet of a workbook and a part of an EPUB book each count as one page. In Word files a page begins where the file records a page break or where Word last placed one. The other formats have one page. Widths, heights and positions are 0, because these files do not state them.

**Structure.** Headings, lists with the numbers a reader would see, tables with merged cells, footnotes and endnotes, headers and footers, captions, links and inline styles are taken from the file. In Word and OpenDocument files the numbers of lists and headings are computed from the numbering definitions. On slides the text is placed in reading order by position, and speaker notes follow under the heading "Notes". The cells of a workbook are written as the program would show them, with their number and date formats. A formula without a stored result is shown as the formula. Regions of a sheet separated by empty rows or columns become separate tables. A mail message gives its subject as the title, then its sender, recipients and date, and its body. Attachments are named and not read.

**Formulas, charts and diagrams.** Word and OpenDocument formulas are written in LaTeX between `$` signs. The values of a chart are written as a table under its title, except in a workbook that already shows them in a sheet. The texts of a diagram are written as a list.

**What is left out.** Comments and tracked deletions are left out, and tracked insertions are kept. Hidden text and hidden shapes are left out. Hidden sheets, rows, columns and slides are kept. Each of these is reported in the routing reasons of the page. Embedded documents are not read, and this is reported.

**Accounting.** The letters and digits of the text parts of the file are counted separately from the reading. The count must equal the number written. A difference is reported as a finding with the tier `review`.

**Damage.** When a part of a file cannot be read or is missing, for example one slide, one sheet, a header or a chart, the rest of the file is read and the part is named in a finding. A file whose main part cannot be read is refused.

**Tiers.** A page has the tier `review` when there is a finding, `vision` when it holds a picture without a description, and `deterministic` otherwise.

**Limits.** One part of a file may hold at most 512 MiB after decompression. Cells beyond row 1,048,576 or column 16,384 are left out and reported. A CSV file may hold at most 20,000,000 cells. HTML nested more than 4,000 levels deep is read without its structure, and this is reported.

## 5. Routing

Each page is assigned one tier. The table below is for PDF files. Section 4.4 gives the rules for the other formats. The tier states what further processing the page would need. The parser reports the tier. It performs none of that processing, except the reading of scanned pages by local OCR (section 4.1) and the reading of tables and page structure by the local models (section 4.3), when they are requested; the tier is then assigned to the page as read.

| Tier | Assigned when | Reason text |
| --- | --- | --- |
| `ocr` | The page has fewer than 16 letters and digits, no region has been read by OCR, and the check below did not find that its text explains the page | "no usable text layer", or "scanned or image-only page: no usable text layer" |
| `ocr` | More than 2 percent of characters could not be decoded | "text layer contains undecodable characters" |
| `ocr` | More than one fifth of the letters, digits and private-use characters are private-use code points | "much of the text uses a font with no Unicode mapping" |
| `ocr` | A raster region has not been read | "image region has not been read by local OCR" |
| `vision` | OCR found no words in a region without a detected table grid | "local OCR found no text in the image region; inspect its visual content" |
| `review` | The page could not be opened | "the page is damaged and could not be opened; its content is missing" |
| `review` | OCR examined a ruled image region | "ruled image region: verify the table cells against the source image" |
| `review` | Every recognized word matched a native word | "OCR matched existing words; verify other image content against the source" |
| `review` | OCR added words to a region | "check recognized text against the source image" |
| `review` | The page holds words read by local OCR | "text was read from the page image by local OCR" |
| `review` | The text is an OCR layer | "text comes from an embedded OCR layer of unknown quality" |
| `vision` | The page has a picture region covering at least 3 percent of its area, other than a background image | "N figure(s) may carry information not in the text layer" |
| `review` | Table alignment or the rows inside a grid are uncertain | "table rows or cell structure need confirmation" |
| `deterministic` | None of the above | "native text layer reconstructed deterministically", or "the page is blank" |

**Short pages.** A page with fewer than 16 letters and digits can be a scan, or it can be a slip sheet, a page number or a blank page. The command `parse` draws such a page at low resolution, unless an image region is already reported or the text holds no more letters and digits than other signs. It compares each pixel with its neighbors. Edges inside the boxes of the words, along ruled lines and along the borders of filled boxes at least 36 points long are explained. If fewer than 40 edge pixels remain, the text explains the page. Otherwise the area of the remaining marks is recorded as a region that has not been read, and with `--ocr` that region is read. A drawing that takes more than 30 seconds is stopped, and the page is then reported as having no usable text layer.

The first applicable text-layer reason is recorded. The parser adds image and table reasons with their affected regions. The page takes the highest tier among those recorded, in the order `ocr`, `vision`, `review`, `deterministic`.

## 6. Accounting

For a PDF, after reconstruction the parser verifies that every word of the file, and every word read by local OCR, belongs to exactly one element, and that the count of non-space characters in the elements, plus the hyphens removed at line ends, equals the count in the file. If either check fails the parser writes nothing for that file and reports the counts. The parser's automated tests assert this check, and every measurement run of section 7 exercises it.

## 7. Measurements

See the [December 2026 parser comparison](PARSER_COMPARISON.md) for local timings, scores, coverage and known omissions.

Use the [archived comparison guide](../tools/bench/comparison/README.md) to run `dp_pair.py` against published Nutrient Markdown or `trial_parsebench.py` against Nutrient DWS Agentic on three ParseBench v1 tasks. Stage the public inputs separately. Only aggregate holdout results are for reporting.

The first measurements below date from 2026-11-10. Subsequent runs are dated separately. Keep test documents and third-party outputs outside the repository.

Use a Python 3.12 or later virtual environment with `tools/bench/requirements.txt`. Install the dependencies in that environment. The isolated scorer skips user site packages. The three drivers accept `--pdfium FILE` to select a library. Otherwise Librarian uses its normal engine lookup. `tagged.py` also needs Poppler's `pdfinfo` on PATH. `sweep.py` accepts `--jobs` (default 4) and `--timeout` in seconds (default 60).

Give `benchmark.py` and `tagged.py` a new or empty `--out` directory outside the input trees. The drivers refuse a link as the destination and claim the directory with an exclusive `.run-guard` file. Keep each run in its own directory. An unsuccessful run may leave diagnostic files. Neither command clears the directory for a retry. Each reads regular PDFs at the top level, rejects ambiguous output names, checks the parser exit status and requires one matching Markdown file per input.

### 7.1 Human ground truth

The collection is [opendataloader-bench](https://github.com/opendataloader-project/opendataloader-bench) at commit `7af1d8f`: 200 single-page PDFs with hand-made reference Markdown. Three scores are computed. NID measures text and reading order. TEDS measures table structure. MHS measures the heading hierarchy. The overall score is their mean over the documents to which each applies. The scorer in `tools/bench/score.py` was written for this project from the published definitions; it reproduces the published scores of three other engines to four decimal places.

Odd-numbered documents were used during development. Even-numbered documents were held out: their aggregate was read, and no single document was examined.

| Documents | Librarian | Nutrient | Highest published |
| --- | --- | --- | --- |
| Development half (100) | 0.887 | 0.876 | 0.901 |
| Holdout half (100) | 0.866 | 0.894 | 0.912 |
| All (200) | 0.876 | 0.885 | 0.907 |

| Score, all 200 | Librarian | Nutrient | Highest published |
| --- | --- | --- | --- |
| NID | 0.921 | 0.925 | 0.934 |
| TEDS | 0.707 | 0.708 | 0.928 |
| MHS | 0.802 | 0.819 | 0.821 |

The scores were taken again on 2026-11-19, after the reading of scanned pages by local OCR was added, without the OCR option. They were unchanged: 0.8868 on the development half, 0.8660 on the holdout half and 0.8764 on all 200.

On 2026-12-11 the same 200 PDFs produced the same development, holdout and combined scores after the changes for mixed raster pages and stacked table rows. The independent field document was USDA NASS’s March 2025 *Honey* report. A previous build collapsed states into one visual row. In the revised extraction all 63 state and summary records on pages 2 and 3 retained their labels, six measurements and two header bands. All 378 measurements matched a separate Poppler reading. Passage lookup for Ohio's production returned the printed 2023 and 2024 cells, 1,300 and 1,254 thousand pounds. The expanded tables affect the source map, Markdown and listening editions. [USDA report](https://release.nass.usda.gov/reports/hony0325.pdf)

The parser before the rebuild scored 0.747 and failed on five documents. Of the 14 engines with published results, four score higher on all 200 documents: opendataloader-hybrid (0.907), Nutrient (0.885), docling (0.882) and one opendataloader variant (0.877).

For that run, the holdout figure gives a better estimate of performance on unseen documents. On the holdout half the parser scored 0.028 below Nutrient. The difference is in tables (0.654 against 0.702) and headings (0.793 against 0.848).

```sh
python3 tools/bench/benchmark.py --librarian target/release/librarian \
  --bench /path/to/opendataloader-bench --out /path/to/results
```

Use a fresh destination to repeat the local comparison in §7.10. The example uses the previously saved hybrid Markdown from the benchmark. It runs the Java converter and the scorer you name. Use a trusted JAR and a reviewed copy of the upstream scripts with their dependencies installed. Put Java 17 on PATH.

```sh
bench=/path/to/opendataloader-bench
python3 tools/bench/benchmark.py --librarian target/release/librarian \
  --bench "$bench" --out /path/to/comparison \
  --opendataloader-jar /path/to/opendataloader-pdf-cli.jar \
  --compare hybrid="$bench/prediction/opendataloader-hybrid/markdown" \
  --upstream-evaluator "$bench/src/evaluator.py"
```

| Option | Effect |
| --- | --- |
| `--opendataloader-jar FILE` | Runs the local Java CLI serially on the same PDFs with the settings in §7.10. |
| `--compare NAME=DIR` | Adds saved Markdown. Repeat for other engines. Names use 1–32 lowercase ASCII letters, digits, hyphens or underscores, starting with a letter or digit. Reserve `librarian` and `opendataloader` for the live runs. |
| `--upstream-evaluator FILE` | Runs this evaluator for every engine. By default the independent `score.py` scores every engine. A benchmark checkout alone never selects an external evaluator. |

The PDFs and reference Markdown must have matching, distinct numeric IDs. Each comparison needs the same set of UTF-8 Markdown files. The command scores the predictions again, ignoring stored evaluation scores. It checks document IDs and the set of documents contributing to each metric before reporting by split. An absent metric is shown as `n/a`. Keep individual held-out documents and their results out of development analysis.

A successful run writes the parsed Markdown in `md/`, layout files in `json/`, a separate `workspace/`, Markdown and evaluator outputs in `predictions/<engine>/`, and Librarian's evaluator output in `scores.json`. Use `report.json` for aggregate results, document counts, conversion arguments with paths removed, and SHA-256 fingerprints of the inputs, predictions, drivers, evaluator and explicitly selected engines. Times cover the local conversion and output check. Saved predictions have no conversion time. For a repeatable comparison, record the engine installation, evaluator checkout and environment as well.

To score an existing pair without conversion, use `python3 tools/bench/score.py TRUTH_DIR PREDICTION_DIR [--json NEW_FILE] [--worst N]`. The two Markdown sets must match. `--worst` lists only odd-numbered development IDs.

### 7.2 Structure declared by the author

Nine tagged PDFs, 432 pages. Each file's own structure tags are read with Poppler and serve as the reference. On the Apple Style Guide (244 pages): list items, precision 0.99 and recall 1.00; headings, precision 0.82 and recall 1.00; text similarity 0.999. That file has 91 heading tags that carry text. An earlier note in this project gave 203; the other 112 are empty tags.

This comparison uses Poppler's structure tree. The parser itself does not read these tags. `tagged.py` stores the extracted references in `truth/` and the predictions in `md/`. `python3 tools/bench/tags2md.py INPUT.pdf NEW.md` extracts a single reference. A failed Poppler invocation or a tree with no usable blocks stops the comparison. A PDF can declare itself tagged while returning an empty tree.

```sh
python3 tools/bench/tagged.py --librarian target/release/librarian \
  --pdfs /path/to/tagged-pdfs --out /path/to/tagged-results
```

### 7.3 Agreement with Nutrient on two of the owner's documents

`crates/librarian-native/examples/layout_bench.rs` matches the parser's words to a Nutrient response for the same file and compares the labels.

| Measure | Make It Rain (57 pages) | Apple Style Guide (244 pages) |
| --- | --- | --- |
| Librarian parse time | 100 ms | 666 ms |
| Nutrient response time | 11,746 ms | 57,532 ms |
| Librarian words matched to Nutrient words | 99.89% | 99.90% |
| Reading-order discordance | 0.012% | 0.005% |
| Headings, precision / recall | 96.8% / 44.3% | 75.9% / 69.7% |
| List items, precision / recall | 100% / 100% | 99.5% / 99.5% |
| Table words, precision / recall | no tables | 100% / 94.6% |
| Footers, precision / recall | 98.1% / 100% | 100% / 100% |
| Pages with a table: Librarian / Nutrient / both | 0 / 0 / 0 | 12 / 13 / 12 |

These figures measure agreement between two programs. They are not a measure of correctness. Nutrient labels emphasized sentences in Make It Rain as headings, and labels bold lead-in lines in the Apple Style Guide as headings where the author's tags mark them as paragraphs. Following the author's tags lowered heading agreement with Nutrient on that file and raised precision against the tags from 0.66 to 0.82.

```sh
cargo run --release -p librarian-native --example layout_bench -- \
  --pdfium /path/to/libpdfium document.pdf nutrient.json
```

Several pairs of PDF and response may be given. `--explain` lists the disagreements.

### 7.4 Robustness

1,869 PDFs from the test collections of pdf.js, pdfminer, pdfplumber, pypdf, camelot, OCRmyPDF, veraPDF, docling and unstructured were parsed, each in its own process.

| Outcome | Files |
| --- | --- |
| Parsed | 1,822 |
| Refused with a stated reason | 47 |
| Crashed, exceeded 60 seconds, or failed accounting | 0 |

Of the 47 refused, 24 were damaged or not PDF files and 23 were password-protected. Parse time was between 4 and 14 milliseconds per page on the two machines used.

A December 11, 2026 field sweep ran 242 files in separate processes. These included the 200 benchmark PDFs, the USDA report, mixed and raster controls, and 36 additional documents from pdfplumber and Camelot. It parsed 240 files and 293 pages. The two password-protected inputs produced an explicit refusal. No process crashed, timed out or failed word accounting. This is a separate sample from the 1,869-file run above.

```sh
python3 tools/bench/sweep.py --librarian target/release/librarian /path/to/pdf-collections
```

On 2026-12-26 the 1,699 files of section 7.11 were parsed three times without models by long-lived worker processes, which share the files differently each time. All 1,637 layouts were equal in the three runs, apart from the recorded times. With the build before the parser set the adjustable font, 43 of them differed between four runs. 41 of these use a font that the file does not contain.

### 7.5 One brochure

On 2026-11-10 the owner supplied a six-page product brochure with photographs, a shaded panel of captioned illustrations, and a 39-row specification table beneath a dimensioned drawing. The first parse was wrong in the ways listed. Each fault was corrected by a rule of section 4.2. With those rules the holdout score of section 7.1 rose from 0.859 to 0.866.

| Fault | Rule |
| --- | --- |
| Text in the shaded panel was taken as one picture and its columns were interleaved | A single shape that encloses running text is a panel |
| The label column of the table became one cell | Borders that break at the same position form one grid when a drawn line crosses both |
| The drawing above the table was joined to it | Borders with no line across both and with different extents are separate |
| The shaded header band was left out of the table | Borders that run past the last drawn line to a common end close a row |
| A line of text was divided at the edge of a figure | A line of text is never divided by the edge of a figure |
| An italic lead-in was separated from its sentence | An italic line that runs on into a sentence is not a separate block |
| The footer, set partly in large type, was taken as a table | Widely different sizes within one column are not a table |
| Footnotes marked with daggers were merged | A reference mark opens a footnote |

Three faults remain on that brochure. Photograph captions follow the text of their page instead of standing beside their photograph. A decorative dash under the cover line is kept as a line of text. The telephone number and web address are labelled as headings because they are set in large type.

### 7.6 Regression reference

Eighteen multi-page documents from the docling test collection are compared with docling's own output for them. The overall agreement rose from 0.569 to 0.714 during the rebuild. docling's output contains errors of its own. This comparison is used only to detect unintended changes.

### 7.7 One scanned document

On 2026-11-19 a two-page PDF of page images only, holding 811 words, was parsed with `--ocr`. Tesseract read the pages. The run took 4.1 s. The heading and five paragraphs were reconstructed. This is one document and one run. The bundled OCR engine was not run on this path, because its models could not be downloaded in the development container. The accuracy of the words read was not measured.

### 7.8 Mixed pages and retained source cells

On 2026-12-11 the fast cleaner processed seven representations of one feed report with zero provider requests. They were a native PDF, an image-only PDF, a PDF with a selectable heading above the scan, a rotated PDF with a partial invisible text layer, a JPEG, a PNG and an orientation-tagged JPEG. Each produced an eight-cell table with the headers Pen and Bales and the rows North/17, South/31 and West/23. The native PDF completed. Tesseract 5.5.2 read the six raster variants and their tables carried review findings. The invisible 31 in the rotated PDF appeared once. Looking up 31 in the mixed document returned page 1, zero-based row 2 and column 1, and a crop showing that value. The standalone image assets matched their input bytes.

Without the OCR option, the mixed PDF retained its native heading and identified its unread image region. A separate text-free landscape illustration produced a picture and a request for visual inspection. These controls cover the specified layouts and engine.

### 7.9 Native statistical tables

The March 14, 2025 USDA *Honey* report contains two seven-column tables with ruled column borders and unruled data rows. The earlier parser combined all the state names into one cell and all values of each measure into the adjacent cells. The revised parser recovered 41 records on page 2 and 22 records on page 3. All 63 row labels and 378 measurements matched the corresponding printed rows extracted independently with Poppler. Ohio produced 1,300 thousand pounds in 2023 and 1,254 thousand pounds in 2024. [USDA report](https://release.nass.usda.gov/reports/hony0325.pdf)

### 7.10 Local comparison on 2026-12-22

The same 200 inputs were scored with the [upstream evaluator](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109). The local programs ran locally without OCR or a model service. The hybrid row uses the benchmark's stored predictions. No hybrid service was timed. The earlier installation was the Mac build preceding this change. The input PDFs, reference Markdown, evaluator sources and saved hybrid evaluation matched the pinned repository.

| Output | Overall | NID | TEDS | MHS |
| --- | ---: | ---: | ---: | ---: |
| [OpenDataLoader local](https://github.com/opendataloader-project/opendataloader-pdf/tree/6c1cc2ac28bf70c613250815591773c39564f4de) | 0.84319 | 0.91364 | 0.48312 | 0.75728 |
| Librarian before | 0.87641 | 0.92135 | 0.70684 | 0.80240 |
| Librarian revised | 0.88562 | 0.92488 | 0.76931 | 0.81554 |
| OpenDataLoader hybrid, stored | 0.90657 | 0.93373 | 0.92764 | 0.82078 |

The revised development score was 0.90398. Local OpenDataLoader scored 0.83378 on the held-out half. On the held-out 100, overall rose from 0.86602 to 0.86726 and TEDS from 0.65369 to 0.66471. Most of the measured gain came on development pages. The stored hybrid predictions still led on held-out table structure.

On an 8 GB Apple M2 Mac the median elapsed time over three warmed, serial runs was 0.90 s for revised Librarian, 3.57 s for the earlier build and 3.53 s for the local Java program. Median peak resident memory was 91.5, 59.4 and 208.1 MB respectively. These are process launch through exit times for the batch with both Markdown and JSON output on the internal SSD. Starting order rotated. Each run's Markdown matched that engine's scored output byte for byte. JSON detail, output sizes and write policies differ. These measurements do not predict speed on scanned pages or large books.

* Librarian used `parse --plain --furniture --words` and the bundled PDFium.
* The Java 17 build at tag `v2.7.0` used `-Xmx512m -XX:+UseSerialGC -XX:ActiveProcessorCount=2`, one conversion thread, `--format markdown,json --table-method cluster --image-output off`.
* The separate robustness sweep included 261 files. It parsed 259 covering 7,046 pages and refused two protected files. No crash, timeout or word-accounting discrepancy was reported.
* On page 4 of the USDA report, the price, income and expenditure, queen and package, and worker tables have different headers. Three share column boundaries. The revised reader separated all four. All 52 reported values resolved to individual source cells containing the corresponding word centers measured with Poppler. Two prices of 2.12 in one row resolved to distinct columns 3 and 6.

On 2026-12-22 the comparison was repeated with the command in §7.1 and a fourth set of saved predictions from the preceding Librarian installation. Markdown from both local converters matched their earlier timed outputs byte for byte. The independent and upstream evaluators agreed on all 48 aggregate means across four engines, three splits and four measures. The overall and NID counts were 200. TEDS covered 42 documents (17 development, 25 held out) and MHS covered 107 (63 development, 44 held out). Librarian kept running headers and footers. The Java heap and CPU settings were specific to that JVM. The comparison measures those configurations. A match on this collection establishes no general equivalence between evaluators.

### 7.11 Local models and OCR, 2026-12-25

The collection, the split and the scorer are those of section 7.1. The run used Linux with four processor cores and no graphics processor. The other engines are scored from the predictions stored with the collection or from a local run of the version named in the table.

| Holdout half (100) | Overall | NID | TEDS | MHS |
| --- | --- | --- | --- | --- |
| Librarian | 0.870 | 0.916 | 0.670 | 0.800 |
| Librarian `--ocr` | 0.885 | 0.932 | 0.702 | 0.804 |
| Librarian `--ocr --structure=all` | 0.943 | 0.959 | 0.922 | 0.880 |
| OpenDataLoader hybrid, stored | 0.912 | 0.934 | 0.921 | 0.821 |
| Nutrient, stored | 0.894 | 0.927 | 0.702 | 0.848 |
| Docling, stored | 0.894 | 0.907 | 0.922 | 0.828 |

On the development half the three Librarian runs scored 0.909, 0.921 and 0.946. The difference in tables between Librarian with the models, OpenDataLoader hybrid and Docling is too small to rank them. The 200 pages took 25 seconds with OCR and 119 seconds with OCR and the models on every page.

Bold and italic on scans were measured on 88 page images made from PDFs whose fonts are known. Of the bold words, 71 percent were found, and 86 percent of the words reported as bold were bold. For italic the figures are 94 and 93 percent. A page set entirely in bold is reported as regular, because the weight is judged against the lightest common weight of the page.

The sweep of section 7.4 was repeated on 1,694 files with 4,558 pages, without models. It parsed 1,637 and refused 57: 34 are password-protected and 23 are damaged or not PDFs. No process crashed and no accounting check failed. The parse time was 4.8 ms per page.

A second sweep of 480 of these files used `--ocr --structure=routed` in long-lived processes. It parsed 471 files with 1,721 pages, of which local OCR read 180 and the models 308, and refused 8. One file ended the process: PDFium aborts when it draws the malformed JPEG 2000 image of `jpx_numcomps.pdf` from the pdf.js collection. That file parses without `--ocr`.

The parser now reads files in worker processes. On the same computer the 200 pages of the collection took 0.6 seconds without OCR and 19.8 seconds with it. The sweep collection of 1,699 files took 6.4 seconds without OCR: 1,637 files with 4,558 pages were parsed and 62 refused, of which 34 are password-protected, 23 damaged or not PDFs, and 5 links to missing files. With `--ocr` it took 455 seconds, with the same files parsed and refused. `jpx_numcomps.pdf` ended its worker twice and was then read without OCR, with a note. No other file was affected.

### 7.12 Decision trees, 2026-12-26

These figures are for `parse` without `--ocr` and without `--structure`. The collection, split and scorer of the first table are those of section 7.1.

| Holdout half (100) | Overall | NID | TEDS | MHS |
| --- | --- | --- | --- | --- |
| Librarian, section 7.11 | 0.870 | 0.916 | 0.670 | 0.800 |
| Librarian with the decision trees | 0.891 | 0.929 | 0.743 | 0.819 |
| Nutrient, stored | 0.894 | 0.927 | 0.702 | 0.848 |

On the development half the overall score rose from 0.909 to 0.917.

The second collection is [ParseBench](https://huggingface.co/datasets/llamaindex/ParseBench), 503 pages with tables. It was divided by source document into 211 pages for development and 292 held-out pages, of which only totals were read. The score is its table measure, the mean of cell content and matching records.

`tools/bench/parsebench.py` makes the division and the scores. It needs the Python of an environment with [parse-bench](https://github.com/run-llama/ParseBench) installed and a downloaded copy of the collection. A page belongs to the development half when the SHA-256 of its document's name, without the page number, is an odd number. `--out` must name a new or empty folder.

```sh
python tools/bench/parsebench.py --librarian target/release/librarian \
  --data /path/to/ParseBench --out /path/to/new-folder \
  --half dev --group table --pdfium /path/to/libpdfium
```

`--half` takes `dev`, `hold` or `all`. `--group` takes `table`, `text_content` or `text_formatting` and can be repeated; without it all three are scored. `--ocr`, `--structure` and `--library` are passed to the parser.

| Tables | Development | Held out | All |
| --- | --- | --- | --- |
| Librarian before | 0.531 | 0.549 | 0.542 |
| Librarian with the decision trees | 0.754 | 0.632 | 0.684 |
| The same, with every piece inside a field joined to it | 0.769 | 0.637 | 0.692 |
| Nutrient, published | | | 0.721 |

The gain on the held-out pages is less than half of that on the development pages. The held-out figure is the better estimate for unseen documents. The most frequent faults there are two tables read as one and a wrong number of header rows.

The test part of DocLayNet was not used for fitting. On 1,630 of its pages people marked 831 tables. The number found with the right extent rose from 454 to 524, and the number of places wrongly taken for a table fell from 377 to 148. The number of tables missed altogether rose from 70 to 100.

The sweep of section 7.4 was repeated on the 1,699 files. It parsed 1,637 with 4,558 pages and refused 62, as before. Every word was accounted for in every file. It took 7.2 seconds, against 5.6 seconds for the build before the change.

### 7.13 Other formats, 2026-12-25

The files are test files from the source packages of pandoc, Apache Tika, python-docx, python-pptx, oletools, odfpy, pyexcel and python-calamine. They stay outside the repository.

| Format | Read | Refused | Accounting differs |
| --- | --- | --- | --- |
| `docx`, `docm`, `dotx` | 273 | 7 | 1 |
| `pptx`, `ppsx` | 213 | 2 | 0 |
| `xlsx`, `xlsm`, `xlsb` | 65 | 13 | 0 |
| `doc`, `ppt`, `xls`, `rtf` | 176 | 11 | 1 |
| `odt`, `ods`, `odp` | 83 | 2 | 0 |
| `html`, `epub`, `eml`, `msg` | 68 | 0 | 0 |

The refused files are password-protected, damaged, of a kind older than those of section 2, or refer to a text outside the file. The two files with a difference were also read, and carry the finding described in section 4.4.

The 526 modern Word, PowerPoint and Excel files were also converted with LibreOffice to the older and the OpenDocument formats, and the two readings were compared word by word. Accounting agreed for every converted file. The words that differ come mostly from formulas, charts, diagrams and number formats that the conversion changes.

In a further test, parts of these files were damaged at random before reading: cut short, overwritten, repeated, removed, or given extreme numbers. 661,000 damaged files were given to the parser. Each was read or refused, without a crash and in less than four seconds.

Images were tested with one page of the benchmark collection at 200 dots per inch, saved as 28 TIFF files that differ in compression, tiling, colour encoding, byte order and orientation. With `--ocr`, 26 of them gave between 94 and 97 percent of the words of the reference text. One stored with half of its rows gave 76 percent, and one tiled LZW file was refused. Eight JPEG files covered the eight recorded orientations, and each gave at least 93 percent. 14,500 damaged image files were read or refused without a crash.

### 7.14 Right-to-left text, 2026-12-26

Paragraphs of Arabic, Persian, Urdu and Hebrew from the [OPUS-100](https://huggingface.co/datasets/Helsinki-NLP/opus-100) collection were typeset as PDF files, so that the correct text is known. Three fifths of them hold Latin words, brackets or numbers. Chromium set 16 files, one for each combination of script and typeface, and LibreOffice set six of them a second time. The score is the share of words that agree with the original, as F1, first without and then with regard to their order. The rules were written on two other draws of paragraphs. The figures are for a third draw of 22 files that was made after the rules were finished.

| Parser | Words | Words in order |
| --- | --- | --- |
| Librarian | 0.998 | 0.998 |
| Librarian before the change | 0.570 | 0.562 |
| LiteParse 2.26, without OCR | 0.792 | 0.639 |
| Poppler 24.02 `pdftotext` | 0.712 | 0.708 |
| PyMuPDF 2.3 | 0.675 | 0.578 |
| PDFium text, pypdfium2 5.16 | 0.631 | 0.617 |

The seven Hebrew files had no wrong word. The lowest score was 0.988, for a Persian file. Most remaining differences are zero-width characters that leave no trace on the page.

`tools/bench/typeset.py` makes the files and scores them. `make` needs `pyarrow`, Node with Playwright, LibreOffice, the OPUS-100 files and unpacked `@fontsource` packages.

```sh
python tools/bench/typeset.py make --out /path/to/set --texts /path/to/opus --fonts /path/to/fonts --seed 23
python tools/bench/typeset.py score --out /path/to/set --librarian target/release/librarian
```

### 7.15 Historical careful reading of scans, 2026-12-26

The following scores used the previous PaddleOCR-VL reader. The LightOnOCR 3 replacement requires its own measurement. The parse ledger settings for careful runs include the pinned vision digests and source-check version so old checkpoints cannot supply these scores.

The text part of [ParseBench](https://huggingface.co/datasets/llamaindex/ParseBench) has 506 pages, divided as in section 7.12 into two halves of 253. The score is its content faithfulness, the mean of text correctness and reading order. Both runs used `--structure=all` on four processor cores without a graphics processor.

| Text | Development | Held out | All | Time |
| --- | --- | --- | --- | --- |
| Librarian `--ocr` | 0.852 | 0.841 | 0.847 | |
| Librarian `--ocr=careful` | 0.858 | 0.844 | 0.851 | 35 and 28 minutes |
| Nutrient, published | | | 0.845 | |

Most pages hold no doubtful line and do not change. On the development half 35 pages gained more than 0.005 and 4 lost more than that. The largest gain was 0.296 and the largest loss 0.024. The reading takes one to two seconds for each doubtful line on this computer, so that a page of poor print takes minutes. The gain is large on pages that are hard to read and small on average.

The limits of the check were set on 272 doubtful lines from 40 pages that had been damaged on purpose by blur, low resolution, fading or fax. The model read 148 of these lines without sufficient support, and 113 of the 148 had more than 40 percent of their characters wrong. These lines are refused. On the 124 supported lines with at least four characters the figures are:

| Reading | Characters wrong | Words right, of 962 | Words unlike the print |
| --- | --- | --- | --- |
| Recognizers only | 25.5 % | 387 | 301 |
| With the words that passed the check | 10.0 % | 773 | 92 |
| Text of the model without the check of words | 8.2 % | 819 | 50 |

The check of words gives up part of the gain. A word that it refuses shows the reading of the recognizer, which is often recognizable as damaged, in place of a fluent word that the image does not support.

`tools/bench/parsebench.py --group text_content --structure all --ocr=careful --llama-server /path/to/llama-server` selects the current reader for a new measurement.

## 8. Rules for changing the parser

These rules are stated in `AGENTS.md` and apply to every change to reconstruction.

1. Measure on more than one document. Do not set a threshold to suit one document.
2. Run the benchmark of section 7.1 and read both halves. Do not examine individual holdout documents.
3. Run the sweep of section 7.4. It must end with no crash, no timeout and no accounting failure.
4. Keep test documents and the outputs of other products outside the repository.

## 9. What the parser does not do

- **Scanned and mixed pages.** Both can contain unreadable tables, images or text. An unread raster region receives the `ocr` tier even when other parts of the page have native text. A region yielding words is reported for review. A region yielding no words requires visual inspection or table review. Section 4.1 describes the region limits.
- **Pictures.** The parser reports each picture’s position. A fast cleaning job also publishes a local copy of the printed illustration. Model descriptions of PDF pictures are outside this pipeline.
- **Tables without ruled lines.** Without `--structure` these are the least accurate result.
- **Bold lead-in lines.** In a document without bookmarks, a short bold line above a paragraph may be labelled a heading.
- **Fonts without a Unicode mapping.** A page is assigned to `ocr` when more than 2 percent of its characters are undecodable or more than one fifth are private-use code points. With local OCR such text is read from the rendered page, as section 4.1 describes. Without it, the text is lost, and a font that yields wrong but valid letters is not detected.
- **Structure tags.** They are not read.
- **List boxes.** A list box on a form is read with all the options it shows. The selected option is not marked.
- **Ruled headers over numeric rows.** A grid with complete lower column dividers can govern the following aligned table. Printed boundaries and the spacing of labels distinguish group headings from pieces of the same line. When the PDF also paints a complete set of cell backgrounds, the parser can place the words in those cells before searching for free headings. A record must include its row label and a value or printed dash in every numeric column. Conflicting boundaries or missing values leave the ordinary segmentation in place.

- **Missing page numbers.** On scanned contents lines, a fresh OCR reading can corroborate a damaged final token when the digits already present stay in place. A separate decimal number must be the only candidate beside the line, have room to spare inside the crop and belong to just one entry. These choices require review. A rejected match never fills in a page number from sequence alone.

- **Aligned measurements.** Within a horizontal frame, one band must contain at least six numerical records and a short, separately ruled heading must immediately precede it. One or two measures require ten records and a wider gap after the row labels. The reader checks every amount against its column edge and accounts for missing-value marks as printed. Short rules can assign a heading or unit to several adjacent measures only if they partition the full series. Labels on their own baselines remain independent unless the next record has a tightly spaced, indented lower-case continuation in the same face and no following sibling at that indent. A phrase across a proposed boundary or signs of a second panel outside the band send the frame back to the ordinary gutter reader.

- **Raised digits inside tables.** Studio replays the saved word slots of an unchanged native cell, including each separating space. Only measured suffixes of ASCII digits inside their source cell can produce superscript markup. A hidden, rotated, excluded or linked word cannot supply a marker. Edited cells, changed spacing and ambiguous compositions keep plain digits. The cell value, original text and source coordinates remain unchanged. On continuation pages that require HTML for line breaks, Studio applies any symbol warnings before it renders the cells.

- **Interrupted column dividers.** For a ruled table with a merged numeric cell, look for a full-width rule below the headings. Use the drawn columns to place native words along each baseline. A run of at least four numeric columns needs three complete rows, repeated right edges and a matching tier of individual headings. Leave an omitted value at its measured position. A continuation can rejoin a long label when the typeface, indentation and lowercase opening agree and the following line shows no sibling at that indent. Reject text crossing a label boundary or a secondary stub without a separate numeric code. Keep the original grid on conflicting figures or an incomplete replay of the source word IDs.

- **Stacked panels.** Full-width rules separate headings and records. Each panel needs at least three complete rows and an independently aligned tier of headings. Require letters in two of the labels over a recovered group so an isolated numeric subtotal cannot establish a new panel. When both the labels and repeated right edges support a cut, use the open space between fields to place it. Preserve higher groups and use the measured position of each figure in a sparse row. Inconsistent spacing or a failed source replay leaves the original grid in place.

- **Short continuation tables.** Two records can support a short band when at least six measures per line agree with separate, right-aligned headings. Prefer an established long band. Check for competing columns in neighboring bands. If two lines of notes cross the label and figure columns after a short continuation, allow a separately ruled list beyond those notes. Further rows with multiple measurements still rule out this reading. Numeric text stays in the label only when every record attaches it to the preceding word to the left of all headings. Studio keeps a printed `x` in its measured cell if three other records confirm the numeric column. It leaves the source marker untouched. Numbers with multiple internal dashes do not establish data bands.

- **Repeated phrases in scanned prose.** A rare spelling in a three-word sequence can request a small additional crop when two other passages pair the same neighbors with one similar reading. Ordinary selections keep their places. Studio spends only spare positions after existing text and page references. The phrase itself supplies no replacement. Inspect the ink, especially near a line end.

- **Text behind a later fill.** A late page background or a path with both fill and stroke can obscure text. Studio checks candidate word boxes against the rendered page. An enclosing fill with uniform pixels can exclude a word even when the shape is absent from the table geometry. Studio skips readings excluded as invisible, covered or lacking contrast when it prepares alternatives. Partial coverage, patterns, images and inaccurate boxes can escape this check. Always inspect the original.

- **Public benchmark.** Keep publication failures in the denominator. Score a separate run only when all documents are present and each internal copy agrees with the reported pages. [Studio results and commands](STUDIO_BENCHMARK.md) include both the ordinary outcome and the opt-in comparison.

- **Publication progress.** A source check can skip pages or revisit the same page for a different check. Report the current source page. A candidate image region can be blank. Only the finished edition tells you how many files were saved.

- **Edited text.** A manual edit can make a proposed replacement impossible to locate. The two original readings may still have a unique owner and word boxes. Keep these readings available for source inspection without enabling a replacement. The [inspection contract](STUDIO_SESSION.md#private-ocr-inspection) describes the eligibility checks and private `inspections.json` file.

- **Binding shadows.** An unconfirmed opening bracket attached to a word near the left edge can request a small crop. Skip rows containing a closing bracket. Use spare positions after text, references and spelling checks. Other words in the crop supply optical context only. A person must decide whether the bracket belongs in the text.

- **A printed table of contents.** The base parser identifies the list. During projection, Studio can check the levels of existing layout headings from an OCR layer. It requires an exact title, a unique printed page offset supported by at least three distinct folios and an indentation tied to a printed division. An unlabelled continuation also needs matching inner column starts on a page with that division type two PDF pages earlier. The transcript keeps the original leader dots. The reading edition can shorten them. A missing page number stays missing.
- **Images.** An image file gives no text without `--ocr`. HEIC, JPEG 2000 and camera raw files are not read.
- **Other formats.** Section 4.4 states what is left out. The pipelines of `clean` read office files with their own extraction, and not with this parser.
- **The pipelines of `clean`.** The fast pipeline reads scanned pages as described in section 4.1. Its Markdown edition uses actual figure crops and combines grouped column labels into one Markdown header when the table body is a regular grid. Parse output and the source layout retain merged cells. The background image of a searchable page stays in the source record. A captioned scan can be included when a separate figure crop is unavailable. It cuts the Markdown into sections at its headings, and keeps tables, code, equations and picture marks as they are; see section 9.3 of the terminal reference. The editorial and archival pipelines do not use the parser. The editorial pipeline renders and reads every page as before.

When an authored figure caption introduces screenshots and their labels, OCR can group the menu text into apparent table cells. The reading edition can show the printed illustration with its native callouts. Repeated numerical values in different rows keep their table representation. In the retained layout, `reading_figures` links the caption, crop and selectable labels to the measured elements in `document.elements`. Those elements keep their original cells and word references.

For a captioned, ruled figure with native labels, the reading edition checks whether filled and unfilled cells in the same row carry the visual meaning. When the grid interior contains only those graphical states, it preserves them in the printed crop. Explanations beside the figure keep their selectable text and source coordinates.

## 10. Work not yet done

1. Description of the pictures on pages routed `vision`, and a reading of the pages routed `ocr` that local OCR does not read. The page structure models of section 4.3 in the graphical interface and the fast pipeline.
2. Passing the editorial pipeline of `clean` through the parser, so that pages reconstructed deterministically are not sent to OCR or to a vision model. The fast pipeline already takes a PDF from the parser.
3. Use of the readers of section 4.4 in `clean`.
4. Editing of a document block by block on the layout model, in the terminal interface.
