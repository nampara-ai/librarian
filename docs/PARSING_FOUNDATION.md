# Parsing reference

This document covers the input, output, reading and page reconstruction of the parser, its measurements and its limits. Sections 4.1 to 4.3 and 5 concern PDF files and images, and section 4.4 the other formats. The Librarian reference describes **PDF layout** in the Mac app and local browser in section 2.3, the terminal Parse form in section 5.4 and the `parse` command in section 6.1. Look for `RUST_FOUNDATION.md` in the repository and Mac app runtime, or `README.md` in the native command-line package.

Choose **PDF layout** or `parse` for standalone Markdown and JSON files. Choose **Import** → **Extract locally** for a searchable edition with a retained original. **Clean with AI** can also create an edition using a verified provider. The fast pipeline uses this parser when importing a PDF. A published edition can be exported again through **Export** or `librarian export ID -o FOLDER --format md|txt|okf`.

## PDF Studio projects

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

For `studio audit`, `studio clean` and `studio export`, `--audit-workers 2` allows a second PDFium process to check embedded OCR against visible ink. Both renderers use the same verified PDF bytes. The default is one renderer. Studio keeps one renderer for PDFs over 32 MiB or fewer than two pages to check. The extra renderer changes neither the sampling rules nor the order of reported findings.

Use [PDF Studio](PDF_STUDIO.md) for an editable project outside the library queue. `librarian rip book.pdf` copies the PDF into `book.librarian` and runs PDFium on that copy. It does not call a language model. The standalone `parse` and library workflows below retain their own outputs and OCR settings.

### What the editor reads

The Mac client requests a revision-bound plan before a selected OCR job. It shows protected pages and requires an explicit selection for replacement scans. The Focused plan also tells Clean with AI when to offer existing readings by default. See [the Mac guide](STUDIO_MAC.md) for the selection limits, system check and stop behavior.

The clean audit retains `coverage` and an optional `cached` flag for each completed comparison. A reader checks the labels against the saved totals before exposing them in `origins`. Manual choices and incomplete replies have no cache label. These fields do not affect selection, scoring or the plan ID.

`studio check-held PROJECT --edition EDITION` compares unmarked, single-word holds to the printed pixels of eligible pages with the same reciprocal geometry and conflict checks as `studio plan --against`. It reads each eligible page once without using model responses or OCR caches for the comparison. It skips sensitive pages and keeps counts for noncomparable questions through explicit per-question states. Only a human can decide. Use `--plan-only` for scope and pin `--plan-id` and `--mark-revision` together to detect stale work.

In `studio check-held` reports, a `no_distinct_match` result can carry a `reason`. The value `matches_current` means the OCR word matched the current text at a reciprocal, conflict-free location. The location uses the zero-based `original` and `optical` word slots. The value `ambiguous` includes conflicting or overlapping readings. The value `unlocated` means no usable position or counterpart. A nearby split fragment can prevent a match. This check uses the measured ink of upright words when available. A missing sighting stays unlocated even if the source already records a conflict. An older result without this field is unresolved. Repeating the same OCR reader does not independently verify the word. The command never accepts a change.

When using the bundled likelihood scorer, each reading has its own 256-token window including context. If either side cannot fit, the pair goes to review. The original text remains intact.

In the Mac review panel, **Held for review** runs `studio check-held` for model preferences. **Manual checks** adds `--manual-only` for unmarked manual questions within the attached edition. Each action uses the chosen local reader. The host requires the corresponding report schema. The panel checks the full set of original question numbers, pages and any linked source word before displaying either report. Each group retains its own results until the sheet changes. The panel links disagreements to their original source words. Both readers must locate a word. Missing or ambiguous evidence never counts as a disagreement. Two readings outside the choices must both fit the display limit and differ to qualify. The host validates the source digest, project revision, plan ID, marks and actual reader before showing the result. A second check can be compared with the first on each card. A third reading can be shown privately. A check without eligible pages runs neither reader. The optional Paddle action requires `ocr.paddle.assets_present` from the bundled CLI. No check applies an edit or saves a mark.

After prose and contents, focused OCR uses the remaining crop allowance for suspected page numbers in scanned index entries. A number needs support from other entries in the same index run. The crop includes complete words on the same line. A second reading must agree with the proposed digit while preserving all other digits, separators and range marks. A clipped number, merged word or ambiguous match cannot qualify this way. Entries with two suspect characters stay outside this check.

Pass `--json --job-errors` before a single PDF `rip` or `studio doctor`, `image`, `reread`, `check-held`, `clean`, `verify` or `export` to request a short failure code. The flag leaves normal results unchanged. A failed import can return `librarian.failure.v1` without a path or diagnostic. Preserve the exit status. Check the project before retrying after a stop or a write error.

On linked, equal-sized pages from different originals, two pictures without text can share a place in the comparison when the same crop occurs exactly once on both pages. This keeps an inserted paragraph from moving a comparison to the next logo. The position does not identify the artwork. Inspect changes to the source pixels and check tentative page links.

Studio checks whether later drawing operations hid a text object. A set of closed, unstroked shapes can share one large bounding box. The reader checks the individual shapes before spending its pixel budget when it can verify the entire path in page coordinates. The check uses the full rounded preview window, including its four-pixel margin. If geometry or raster inspection exhausts its budget, a single `--json --job-errors` import stops with `cover_budget` and a one-based `page`. Inspect that page in a private copy of the original. This check cannot certify a redaction.

`studio compare LEFT RIGHT` reports up to twelve disjoint locations per changed page pair on the original unaligned raster grid. Each location includes a half-open pixel box, a rectangle in PDF points from the top left, and a changed pixel count. An unchanged band can separate two locations. Every changed sample counts once across locations, including marks at the page edge. An incompatible grid has no pixel count. The report also identifies up to 24 matched pictures per page with changes inside the same original crop, plus a count of further matches. These counts can overlap. Stamps, fields and overprinted text can change the rendered crop even if the embedded image did not change. Use `--interactive` for the terminal view.

In a scanned table of contents, a page number that jumps backwards can prompt a focused reread. The two neighboring entries and matching headings must locate a unique destination. Studio checks the last printed number and its adjacent label in the scan. A matching optical reading can offer a missing digit or a page number split into two pieces for manual review. The predicted destination alone supplies no text. The check uses only remaining crop capacity and leaves the rest of that line untouched.

On macOS or Linux, run `studio verify-kit KIT --sha256 HASH` from a trusted installation to check a separate Mac Studio kit. Use the root folder containing `SHA256SUMS` and the independently approved SHA-256 of that file, in hexadecimal. Studio compares the inventory with the exact paths and bytes found in the copy. It refuses missing or additional entries, links, special files and commands without execute permission for the current user. It prints the inventory digest, file count and payload bytes on success. A mismatch stops verification. No program from the copy runs. The check covers the packaged files at read time. Verify the publisher, external models, licenses and runtime behavior separately.

**Printed index subjects.** Focused rereading can spend a spare crop on a damaged first word of a scanned index entry. It checks a single word against the print and looks for the spelling on another unprotected page in the same document. A matching reading is a manual choice. The check cannot change a neighboring subject or a page number. A single slash between two terms does not trigger the check. The current rule covers Latin words made of ASCII letters with stray carets or a pair of slashes. Other readings can still need manual comparison. At reread time the supporting occurrence must be a complete visible word outside edit history and sensitive pages. A joined fragment or a word generated by a model cannot supply that support. An inconclusive crop can be tried again. A retained alternative records what was read at that time. It remains a private manual choice even if the supporting passage is later edited.

**Merged table export.** Default Markdown preserves grouped headings as HTML. Large tables in page order are written in one traversal. An out-of-order table retains the source order within each row. Both paths keep the original cell addresses, including the repeated headings of joined pages.

**Saved parses.** This build changes the interpretation of ruled tables with repeated subheadings. A new folder parse uses a new reader revision. Earlier results do not qualify for a skip under the new revision. Use a separate output directory to keep both readings. A saved Studio project retains its original addresses and editing history. Import a fresh project for a new reading.

**Reader memory.** `librarian parse folder -o results --jobs 1 --worker-memory-mib 768` lowers the automatic threshold for each reader to at most 768 MiB, including on retry. This sampled threshold can miss brief peaks and excludes other processes such as a separate vision server. With this option the supervisor aims to check every 250 ms using native resident bytes on macOS, anonymous RSS on Linux or PagefileUsage on Windows. It checks that each reader can be measured before assigning work. If two consecutive checks on a running job fail, the supervisor stops the batch and reports the missing measurements. It stops a reader above the threshold, finishes ordinary jobs and retries the affected file alone in a fresh process with one inference thread and one reading lane. A further failure with OCR or structure enabled can produce a limited reading without those models. Inspect the file’s `attempts` and `note` in the JSON report. Rerun with more room to complete a limited reading. A low threshold can also prevent the limited reading from finishing. If a limited retry finds an earlier complete pair with matching source, settings and file digests, it reports a failure and preserves that pair even with `--replace`.

**Parallel files.** Use `--jobs` to set the maximum number of concurrent files. The coordinator can lower it to fit the estimated free memory and a shared vision server. Without a memory estimate it starts one worker with one page reader. A worker keeps its first structure model warm and releases one spare copy for each extra OCR reader it needs. As files finish, the remaining workers and any ordinary replacements receive the same revised allowance. The estimates help schedule work. They cannot guarantee that a large page will fit.

**Reduced reads.** When a sampled memory or progress limit forces a reduced read, the saved layout summary and the command report include that limit. Review `degradation` and `unread_pages` before using the result. Retry the same output folder with enough memory and the required engines. A completed, unchanged output pair takes precedence over a partial retry.

**Linux limits.** When sizing a batch, Librarian checks the memory limits of the process and its visible parent groups. It considers the throttle and hard limits on cgroup v2 and any combined memory and swap limit on v1. It can count clean inactive file pages toward the estimate. Hidden host limits and other processes can still reduce the available memory after startup.

**Incomplete readings.** `librarian --json parse folder -o results` reports a `status` for each file. `parsed` means that the parser knows of no skipped work. A file can still require review. `failed` means that it could not publish the requested result. `degraded` means that a partial reading was kept. Read `degradation`, `unread_pages` and `note` before using it. The exit code is then 1. Without a value for `--ocr`, a missing engine alone leaves it at 0.

`ocr_unavailable` means that pages need OCR and no local engine is installed. `ocr_incomplete` reports pages that could not be opened or drawn for OCR. `reduced_inspection` means that the reader was stopped while it drew a page, and the file was read again without the search for more text in pictures. `reduced_retry` means that the reader was stopped and the file was read again without OCR, models or saved pictures. The page list identifies known omissions, starting at 1. A page can still have selectable text. The list can be empty after a stopped reader. Pages intentionally skipped with `--ocr=selective` are not reported. Rerun with the same options and leave saved files intact to upgrade a limited reading. If the engine set changed, use a fresh folder.

**PDF library jobs.** Before processing a retained PDF, the worker checks each page for redaction annotations. This includes resumed jobs and previously extracted documents. A redaction annotation, a page or annotation that cannot be opened, or more than 16,384 annotation slots on a page stops the job before it passes page material to an editor or model. Use a private Studio project for inspection. Painted rectangles and other ways of hiding content can escape this check. The check does not examine previously written output or a PDF rendered from an Office input.

**PDF bookmark depth.** Native PDF parsing follows the author's hierarchy, including groups without a local page target. An entry requires a nonempty title and a resolved local page. `parse --words` includes the outline in layout JSON. The reader visits up to 5,000 bookmark nodes. Outline depths above 255 are stored as 255. Markdown headings use levels 1 through 6. A fresh native import uses the revised hierarchy. Existing Studio projects keep their original map.

**Adjacent PDF headings.** In native text, two or more lines set as a single display paragraph can carry separate consecutive bookmarks. The reader can separate them before joining text when each line has a unique matching bookmark on that page, the titles match in order and the destination spacing agrees with the printed lines. It keeps the words, page and source coordinates. A partial sequence does not trigger this split. Image readings and pages with layout model regions keep their own grouping. The section list comes from visible headings, so some bookmarks can still be absent.

**Chapter openings.** Studio keeps two headings separate when each already has its own matched bookmark, even if their spacing resembles one multi-line title. This preserves both heading levels in new projections. An existing project keeps its saved blocks.

**Indexes with leaders.** Studio checks for an Index title on the current or facing page, paired Page labels or an opening letter, a clear gutter and two columns of aligned references. It reads each column down before crossing to the next one. A letter above a lone heading helps identify its indented children. The reader fits the text lines before attaching stray leader marks and uses the aligned page numbers to separate adjacent subjects. An isolated mark beyond a page number stays in the same line without changing its boundary. The reader preserves the printed slots and does not correct damaged digits. A detached printer’s imprint stays after both columns. Check misread digits, wrapped subentries and the occasional missed divider against the scan. The original rows stay in the project.

**Text beneath a painted label.** Removing one PDF text object in memory can leave the visible page unchanged. Studio checks bounded windows where one or more later filled paths enclose an earlier visible text object. When a single closed four-sided clip puts the paint entirely outside the text and its inspection margin, Studio skips that comparison. Touching or uncertain bounds still get checked. It compares pixels with and without each object and requires evidence that removing the enclosing fills reveals ink from that text. White lettering can disappear against white paper even after removing a cover. If the first comparison is inconclusive, Studio repeats it on a black background within the original page budget. This second comparison can only confirm a hold. A visible or uncertain result on black still stops the import. If confirmed, Studio keeps the original evidence in the private project. The page’s `covered_text` binds each affected PDF object to its original word slots, including words that span objects. Studio marks those words as covered and requires review even when a later caption interrupts a solid fill. A cleaning job with the editorial or the archival pipeline stops on a confirmed run before it begins. An incomplete direct-object check can also stop such a job or the import. `librarian parse` and the fast pipeline run the same check and do not stop. They leave the words out and report the page, as described under **Covered text** in this document. Reimport older projects if their source slots cannot be checked. An unfinished PDF extraction requires the same layout, configuration and reader on resume. After extraction is complete, installing or removing an OCR engine does not change the saved reader identity. The source check still runs. The check covers direct page objects. A partial overlap, a nested form, bitmap, invisible text layer or complex clipping can still hide information. These checks cannot certify redaction.

**Inspecting retained PDFs.** The library checks the retained digest on the open file used for PDF inspection and rechecks the file and path before reusing extraction work. A changed source stops the job. A narrow filled path can still cover a full text object. The reader now considers positive-width and positive-height fills even below one point. Page rendering and short comparison windows have limits. Inspect the original for partial covers, complex artwork, hidden text and changes to forms. Studio checks for a stop request again just before publishing an import or a reread.

**Inspect dark marks.** Run `studio dark-regions PROJECT --page 5 --page 8` to review 1–32 distinct PDF pages, in order, without OCR. The JSON reports dark horizontal bands, uniform gray panels and explicit redaction annotations separately, including hidden annotations. The reader requires a confirmed page rotation and bounding box for geometry. Compare each rectangle with the retained PDF. Coordinates are top-left display points. Intersections refer to zero-based original word slots, including excluded slots. A partial intersection describes geometry only. The report contains no word strings or annotation contents. Keep it private. Status `possible_marks` or `incomplete` exits 2. Status `no_candidates` exits 0 and covers only the selected pages. The reader can miss slanted, thin, interrupted or light marks, and flag lines, headings or images. Scans may lack any underlying word slots. This command never removes text, clears a hold or certifies a redaction. Store and review the project on a trusted local volume without concurrent writers. On Windows the inspection opens the retained PDF with read sharing only. The annotation check covers every readable subtype and requires usable bounds for each redaction, including hidden ones. An unknown subtype, unreadable slot or missing redaction bounds makes the result incomplete. A known non-redaction popup outside the page can still leave a general form inspection incomplete.

**Index letters.** In the terminal choose **Reread locally → Dividers**. Use `studio reread book.librarian --mode dividers --plan-only` to see candidate gaps before the first entry for each missing letter. `--pages` limits the pages to render. Replace `--plan-only` with `--output letters.librarian` to make a copy. The mode skips protected and sensitive pages, runs without a cache and rejects `--fresh`. It requires a recognized index with at least two different uppercase Latin letter headings on consecutive eligible index pages or a single eligible page. Only entries with optical text qualify. The normalized mark needs one connected component carrying at least seven eighths of dark pixels. An upright single letter must match the source initial, ignoring case, and score at least 0.5. This is a filter. Engine scores are not calibrated probabilities. Studio adds the uppercase form in the copy. Existing row IDs and words stay in place. Compare the result to print. `reread.json` records `divider_readings` with the source slot, ink box where available, optical tokens, confidence, outcome and any new slot. Disagreements stay out of the text. Page `index_letters` in `blocks.json` preserves each inserted slot, following entry slot, original letter, reader and any reader ID alongside the word’s position and confidence. Further rereads retain this evidence while those word slots exist. A full-page rescan replaces them. Automatic tries fast Apple Vision first on macOS. `--reader tesseract` uses single-character recognition in the full CLI with local English data. `studio clean --reread` does not accept this mode.

**Navigate sections.** `studio sections PROJECT [--offset N] [--limit N]` lists visible headings in this revision in reading order. Skip zero or more entries. The default page size is 50 and the maximum is 200. `studio sections PROJECT --at BLOCK_ID` returns the enclosing path for one visible block, outermost first. A block before the first heading can have an empty path. Hidden, removed and unknown IDs fail. Each item includes the heading and last visible block IDs, inclusive PDF pages, heading level, parent ID and layer. Contents and index entries have their own hierarchy. Levels follow Markdown, from 1 through 6. The list reflects heading edits, undo and redo. It leaves the source map unchanged.

**Reading index margins.** On a two-column index with aligned locators, the reader keeps short instructions above the page labels unless a marginal folio and optional centered title support a running header. Only an isolated label next to the opening initial is set aside there. An ambiguous digit in the gutter can make the reader decline this layout. Small outlying marks keep their source slots. A heading, label or page reference still needs a source check before use.

**Small print below an index.** A slanted line can leave short digits on a separate baseline. Studio checks adjacent word boxes before combining a detached imprint. If the boxes overlap horizontally or sit on separate lines, it keeps the original rows in vertical order.

**Index entries and headings.** In the section navigator, a later index entry alone cannot promote a single lowercase token in ordinary native body text to a heading. This keeps short words between examples and named command results under their actual section. Earlier contents, distinct typography, numbered sections, scans and author bookmarks retain their own evidence.

**Find headings.** `studio sections PROJECT --query "menu commands"` filters the current heading titles before pagination. Matching lowercases the text and collapses whitespace. The phrase must contain a nonspace character. The session `sections` action accepts the same optional `query`. Do not combine it with `at`. The one-based `ordinal` of a heading refers to the unfiltered list for this revision. It stays the same in a filtered list and in an enclosing path. A new revision can change it. Use the block ID and revision to jump.

**Section navigator.** In the Mac app, ⌘J opens Sections. Type part of a heading, press Return or ↓ to focus a result, then press Return to jump to its block. The page number is the PDF page. The path above the list follows the selection or the first visible block on the page. Choose a parent to jump up. Edited titles carry a green dot. The path and results use saved changes in this revision. Find (⌘F) also searches body text.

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

On native pages without layout proposals, the parser checks numeric rows against the drawn columns before using whitespace to infer a table. For a ruled heading above unruled rows, each record must fit the leaf columns. The reader stops at a full-width separator and declines ambiguous leaf headings. An enclosing frame may surround the whole table. A competing grid, an overlapping figure or an unassigned readable word can prevent the join. A repeated heading can be removed across a page break only when the heading rows form a prefix. Data between section headings stay in the reading copy.

For managed engines, `engines install` stops on an unrecognized or missing archive checksum in an existing manifest. Keep that engine folder and move it aside before reinstalling the pinned version. The installer can still update recognized versions listed for upgrade.

Every reread copies the full PDF. Its raw transcript can include text from before manual edits. Keep the copy private. Every child with retained PDF readings uses PDFium to check for later fills. This includes pages outside the work plan and saves with no OCR work. Scan replaces the selected pages with new readings of rendered pixels. If the check fails, inspect `source.pdf` and import a new project. Saved inspection IDs in `inspections.json` carry over. Only matching pairs appear as inspected. `studio clean --reread` includes `detached_pages` in the result when a continuation was removed.

During `studio reread --progress`, the `saving` step has no page number. Wait for a successful exit before using the new project. With `--json --job-errors`, `refinement_check` and `protected_continuation` include the one-based PDF `page` that blocked the copy.

For a short title in the bottom margin of a hidden OCR layer, Studio checks compatible running rows on both sides within four pages. It ignores a separate trailing page number for comparison. The title must match established footers on both sides or a nearby heading. Inferred matches cannot corroborate another recovery. The transcript retains running text.

Rebuilding selected pages can replace the next visible block after a page break. Before replaying edits, Studio checks links across the splice by page, role, layer and rectangle. Paragraphs must still start with the same source word slot and token. Tables must retain their grid and cells. Studio clears incompatible links. For a tight join, it can restore an omitted line-end hyphen from the original word when the stem and visible evidence agree.

After any reread, check `detached_pages` in `reread.json` or **Check page breaks** in the desk. These list pages where a paragraph or table lost its continuation. The list can include an earlier page outside the selection. If detaching would change a protected page, the reread stops without publishing a child.

`studio inspect` counts native, embedded, locally recognized and excluded words separately. In the export receipt, `unexamined_raster_pages` can include scans behind usable text. `pages_needing_ocr` lists only pages with unread regions that still need text. Check `pages_without_text` and `pictures_omitted_from_text` before relying on `text.md`. Empty lists do not establish transcription accuracy or completeness. `studio clean` compares eligible alternatives from `studio plan`. Human-only and marked questions skip inference. A likelihood comparison scores the supplied text directly. Chat comparisons ask the selected model to choose. Both publish a separate edition and a proposed patch. Neither changes the original map or the working text.

### Form and annotation coverage

Studio stops `studio export` and `studio clean` by default for redaction marks, covered words and missing or incomplete annotation surveys. Inspect `sensitive_pages` with `studio inspect`. Use `--sensitive-copy` for an internal working copy only. That option permits model requests during cleaning and leaves the content intact. `coverage.sensitive_pages` and `sensitive_copy` appear in the publication receipt.

New Studio page inputs have an `overlays` inventory. The survey examines at most 16,384 annotation slots. It skips links and retains up to 2,048 other items per page. Each has an original index, kind, visibility flag and optional clipped view rectangle. Missing geometry on a visible item, an unreadable slot or reaching a limit before completing the survey leaves `complete` false. Absent inventories in older inputs mean unknown coverage.

A visible form control can add a picture with nearby labels. Incomplete surveys can keep a full page picture. Check the appearance in the source, especially when fields depend on a viewer. The inventory reads no field value, note body, signature payload or attachment. Other PDF layers, the original and rendered images can contain these data.

The Studio export receipt lists affected pages. `redaction_word_overlap_pages` reports intersections between surveyed redaction rectangles and original word boxes. `redaction_overlap` findings supply page word indices. Hidden redaction annotations also count. `incomplete_redaction_check_pages` lists pages that exceeded the four million word and rectangle comparison limit. Check inventory gaps separately. Unmarked pages may still contain covered text. Keep all files private. Studio cannot apply or certify redactions.

For an illustrated table, `studio inspect --page` and the session `page` request can return `table_symbols` keyed by block ID. A symbol identifies a zero-based `row` and `col` and a source `crop` in page points. Read this map again after an edit or undo. Replacing the cell text removes that symbol from the illustration. Other cells retain their own source crops. The Mac cell navigator uses one-based row and column numbers. A position inside a merged cell selects the full span.

Use `studio review` to inspect individual readings, or `studio mark` with the plan and mark revisions to save progress. `studio select` builds a guarded patch and `studio accept` commits a choice immediately. Reopen the current plan after changes. An edition is tied to its original revision. An unambiguous remaining reading in a partly corrected block can still be reviewed.

Treat an unreadable native glyph with visible ink as unresolved evidence. On supported pages a local reread can supply an alternative that requires human approval. Text previews follow the original word coordinates when blocks move. A preview with `whole_page_fallback` covers the page.

`studio verify EDITION [--project PROJECT] [--expected-receipt HEX]` checks the exact file inventory, BLAKE3 digests and proposal consistency. `--project` also matches the source, original blocks and active revision and replays the proposed changes. A changed mark can block application without changing the text revision. Verification rechecks the receipt at the end. With `--project`, it checks all files and image digests after opening the project, then rechecks Markdown and proposal files by path. The command does not lock the edition. Keep it closed in other editors during verification. Store the receipt digest separately. Verification cannot establish authorship or transcription accuracy.

In the desk, Ctrl+E or F2 applies a text draft. Ctrl+D or F3 saves a separate copy. Esc asks before discarding a changed draft or pending review selection. In review `p` saves the full source page, Page Up/Down scroll, and `s` selects eligible suggestions across filters after confirmation. **Check a saved edition** compares an edition with the open project.

## 1. Purpose

The parser reads a document file and produces a typed description of its contents in reading order: titles, headings, paragraphs, list items, tables, formulas, code, captions, footnotes, pictures and page furniture. For a PDF it works from the text and drawing instructions in the file. For the other formats it works from the structure the file declares. On request it also reads scanned pages with a local OCR engine and finds tables and page structure with local models. Everything runs on this computer, and no service is contacted. The output is the same for the same input and options on the same computer. Careful reading of scans is an exception, because `llama-server` does not promise it.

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
| Electronic invoices | `xml`, if it is an invoice of the kind described in section 3.6 |
| Images | `png` `jpg` `jpeg` `tif` `tiff` `bmp` `webp` `gif` |
| Collections | `zip` `mbox`, with the attachments option of section 3.1 |

For formats other than PDF the content decides how the file is read, and the extension only where the content does not show it. A Word file saved as XML or named `.doc` while holding RTF or HTML is therefore read. Word files older than Word 97 and Excel files older than Excel 5.0 are refused. **PDF layout** in the graphical interface accepts PDF files only.

An image is read as a scanned page, and its text only when a local OCR engine is installed and `--ocr=off` is not given. The orientation recorded in a JPEG or TIFF file is applied. A TIFF file gives one page for each image it holds, except reduced previews, and the ratio of its `XResolution` and `YResolution` rational tags is applied, because fax pages are often stored at half height. Group 3 and Group 4 fax, stripped and tiled LZW (including horizontal differencing), Deflate, PackBits and JPEG compression are read. A TIFF page that cannot be read is left blank and named in the routing reasons of the page. Of an animated image the first picture is read. An image may be at most 16,000 pixels on a side.

A file is refused, with the reason stated, when it is password-protected, when it is damaged or is not a PDF, when it uses a security scheme the PDF engine does not support, or when the PDF engine cannot read it for another reason. The other formats are refused when they are password-protected, damaged, or not of a kind listed above.

The PDF engine is PDFium. A Mac release candidate uses its own bundled PDFium, OCR runtime and models even if earlier engines are present in a library. In a development build the terminal and the trusted graphical launch profile look in the workspace `engines` folder and beside the program. Other folders opened in a graphical session use the PDFium and Paddle engines bundled beside the executable. For local OCR the parser tries Paddle and can fall back to Tesseract on the process search path. In the native Mac app, open setup for the trusted launch profile to check the engines. A development installation can also install missing engines there. Browser connections, private Portals and other folders opened within the app cannot install engines through setup.

## 3. Output


### 3.1 Files

For a source `NAME.pdf` and a results folder, the parser writes `NAME.md` and `NAME.layout.json`. Section 6.1 of the Librarian reference gives the names used when two sources share one, and describes the record `librarian-parse.jsonl` that the parser keeps in the results folder. On retry a matching member is reused and a missing member is written. An intact pair recorded as limited can be upgraded when the source and settings still match. Other conflicting files are preserved unless `--replace` is given. Layout JSON records the source and Markdown BLAKE3 digests. Timing differences are ignored when comparing a repeated parse. On the command line, omitting the results folder prints the Markdown of one document.

**Attached and embedded files.** With the attachments option the parser saves the files that a source holds in the folder `NAME.attachments`, and parses each of them that is of a kind listed in section 2.

| Source | Files saved |
| --- | --- |
| `eml` | The parts marked as attachments, and other parts that are not the text of the message. A picture shown in the text is not saved. For a `winmail.dat` part, which Outlook writes, the files packed in it are saved in its place |
| `msg` | The attachments, except pictures shown in the text |
| `pdf` | The files listed in the document as embedded, as in a PDF portfolio. A file attached to a place on a page is counted and not saved |
| Word, PowerPoint and Excel, in the current and the older binary formats | Embedded documents and packaged files. The data of charts, equations and form controls are not saved |
| `zip` | Every file except hidden ones. One file may hold at most 512 MiB. Together they may hold 200 times the size of the archive, or 256 MiB where that is more |
| `mbox` | Each message, as `00001.eml` and so on |

A message attached to a message is written into the Markdown of the outer message and is not saved as a file. The Markdown of a mail message, an archive or a mailbox links to the saved files. For the other sources the files are saved without a link. A file that cannot be saved, for example an encrypted member of an archive, is named or counted, and reported. Files embedded in OpenDocument, RTF, HTML and EPUB files are not saved.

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
| List item | `- text`. A printed label with a number of up to three digits and a full stop or a closing bracket, such as `4.`, takes the place of the dash when it begins a list or follows the number before it. Other printed labels are kept after the dash. A nested item is set in as far as the text of the item above it. In an entry of a list of contents a row of four or more dots before the page is written as `…` |
| Code | A fenced block |
| Table | A pipe table. A table with merged cells or multiple header rows is written as an HTML table |
| Formula | A displayed formula of a PDF as LaTeX between `$$` signs, with its printed number in `\tag{}`, or in `\tag*{}` when it is not a number between parentheses. With the plain option, the LaTeX without the `$$` signs, then the number as printed |
| Picture | An HTML comment giving the page and the position, or a link to the saved picture with the images option. Labels printed inside the picture, or its description in an Office file, follow |
| Chart read from the drawing | An HTML table of its data with one row for each category and one column for each series. The title is its `<caption>`. Axis titles that the table does not show precede it, and the remarks printed in the chart follow it. A value measured from the drawing has `~` before it, and one line after the table says so. The numbers printed along the axes are not written. See section 4.2 |
| Header, footer, page number | Omitted, unless furniture is requested |
| Hidden text | Omitted |

In paragraphs, captions, footnotes and list items, bold, italic and monospaced runs are marked with `**`, `*` (`***` for both) and backticks, and a link is written as `[text](address)`. Where a reader of Markdown would not take the asterisks for marks, HTML tags such as `<b>` are written: next to a letter when the marked text begins or ends with a sign, as in `<b>費用：</b>每位`, and when the marked text itself contains an asterisk or a tilde. Spaces and unpaired brackets in the address are percent-encoded. A link whose printed text is its own web or mail address, with or without brackets around it, is written once, as printed. Printed list labels retain their styles. Table cells carry inline marks. When every filled cell of a header row is bold throughout, the row is written without bold, because the header mark already sets it apart. The same holds for italic. Bold or italic type that distinguishes some cells or words of a header row is marked. The layout file records the type in every case. Titles and headings omit bold and links. A single fixed-width span over a multiword alphabetic heading is rendered as prose. An inline code run can carry a deletion, link or script. A raised ordinal suffix keeps its superscript when the PDF records that position. In a pipe table the first row is the header row, and a line break inside a cell is written as `<br>`. A paragraph that continues on the next page is joined into one. A table that continues on the next page is joined into one, and repeated header rows are dropped together. A change of unit headers starts a separate table. With page markers requested, `<!-- page N -->` is written before the first element of each page; no marker is written where a paragraph runs on across the boundary.

The plain option omits inline marks and picture comments.

With the redlines option inserted text is written between `<ins>` and `</ins>` and deleted text between `<del>` and `</del>`. The plain option keeps these marks.

With the images option each picture is saved in the folder `NAME.images` as `page-P-N`, where P is the page and N counts the pictures of the document, and the Markdown links to it. For a PDF or an image file the picture is cut from the page as it is drawn at 200 dots per inch, with the labels that belong to it, and written as PNG. A page is drawn at least 900 and at most 2,600 pixels wide. A picture that covers 60 percent or more of a page that also has text is the paper of a scan, or a background, and is not saved. For Word, PowerPoint, Excel, OpenDocument and EPUB files the stored picture is copied unchanged, once for each file, so it can be of a kind that a browser does not show, such as EMF. Pictures inside table cells of these files, and the pictures of older binary Office files, RTF, web pages and mail, are not saved.

### 3.3 JSON

The file `NAME.layout.json` has two top-level members, `summary` and `document`. With the words option it also has `pages`, `fonts` and `outline`. The schema name is `librarian-layout-v2`. Coordinates are in PDF points, with the origin at the top left of the page.

`summary`:

| Member | Meaning |
| --- | --- |
| `status`, `degradation`, `unread_pages`, `note` | Whether the reading is complete: `parsed` or `degraded`, the cause, the numbers of the pages with text that was not read, and the reason in words. See "Incomplete readings" at the beginning |
| `source` | Path of the document |
| `pages`, `words`, `elements` | Counts |
| `ocr_pages` | Count of pages read by local OCR |
| `structure_pages` | Count of pages read by the page structure models |
| `engines` | The readers and models that worked on the file. Each has its `name`, `sha256`, the first 12 characters of the checksum in its manifest, and `pages`, the count of pages it worked on. `sha256` is `null` for Tesseract and for a PDFium library named with `--pdfium`. A PDF read without local OCR and models names PDFium only. A Word or text file names none. A recognizer that was only asked which script a page is in is named too |
| `simplified_pages` | Numbers of the pages laid out from their words alone because the first layout failed or did not pass the accounting of section 6 |
| `amounts` | `in_tables`, the amounts in tables with six or more, and `proved`, those that a sum of their table proves. See section 6.1 |
| `broken_sum_pages` | Numbers of the pages with a sum that does not come out. See section 6.1 |
| `roles` | Count of elements by role |
| `routing` | Count of pages by tier. See section 5 |
| `hyphens` | Line-end hyphens `joined` and `kept` |
| `model_calls` | Always 0. It counts requests to a model provider; the local models of section 4.3 make none |
| `timing_ms` | `open`, `extract`, `layout`, `total` |

`document`:

| Member | Meaning |
| --- | --- |
| `schema`, `format` | `librarian-layout-v2`, and the kind of file read: `pdf`, `docx`, `doc`, `rtf`, `pptx`, `ppt`, `xlsx`, `xlsb`, `xls`, `odt`, `ods`, `odp`, `odg`, `html`, `epub`, `eml`, `msg`, `csv`, `tsv`, `txt`, `xml` or the extension of an image |
| `pages` | For each page: `number`, `width`, `height`, `words`, `tier` |
| `elements` | The elements, in reading order |
| `routing` | For each page: `page`, `tier`, `reasons`, and `regions` where the tier applies to part of the page |
| `stats` | Totals, the measured body size and line pitch, and the accounting counts of section 6 |
| `hierarchy` | Optional whole-document heading tree (`title_order` and `nodes`). Each node records `order`, `element_id`, `page`, `title`, uncapped `depth`, `parent_order`, `parent_id`, `ancestor_orders`, `parent_distance_pages`, governed passage span (`start_order`, `end_order`, `start_page`, `end_page`), primary `source`, `confidence`, `reason`, and, when close parents compete, `uncertain` and `alternatives`. Omitted when empty |
| `references` | Optional cross-references resolved against `hierarchy` and printed folios. Each entry records `source_order`, `source_id`, `source_page`, `governing_order`, byte `span`, `mention`, `kind`, `status` (`resolved`, `ambiguous` or `missing`) and `targets`. Omitted when empty |
| `sums` | For each table with six or more amounts: `table`, the `id` of the element, `amounts`, their count, `proved`, the row and column of each amount that a sum proves, and `broken`, the sums that do not come out. Each of these has `total`, `terms` (`cell`, and `less` for an amount that is taken away), `off`, the printed total less the sum of its terms, and, if there is only one, `likely`, the `cell` and the `value` that would put it right. See section 6.1. Omitted when empty |
| `invoice` | The data of an electronic invoice. See section 3.6. Omitted when the file has none |
| `signatures` | The digital signatures of a PDF file, in the order in which they were made. See section 3.7. Omitted when it has none |
| `earlier` | Earlier states of a PDF file whose text differs from that of today. See section 3.8. Omitted when it has none |

Each element:

| Member | Meaning |
| --- | --- |
| `id` | Identifier, unique in the document |
| `page` | Page number, from 1 |
| `role` | `title`, `heading`, `paragraph`, `list_item`, `table`, `formula`, `code`, `caption`, `footnote`, `picture`, `header`, `footer`, `page_number` or `hidden` |
| `level` | Heading level, 1 to 6 |
| `text` | The text. For a table, the cell texts. For a formula, its words as the file has them |
| `bbox` | `x`, `y`, `w`, `h` |
| `order` | Position in the reading order of the document |
| `font_size`, `bold` | Dominant size and weight |
| `spans` | Inline styles: `start` and `end` byte offsets into `text`, with `bold`, `italic`, `code`, `superscript`, `subscript`, `underline`, `strikeout`, `highlight`, `link` or `change`. A `change` has `edit`, which is `inserted` or `deleted`, and the `author` and `date` that the file records |
| `rows`, `cols`, `cells` | For a table. Each cell has `row`, `col`, `text`, `bbox` and, where they apply, `rowspan`, `colspan`, `header` and `spans`; with the words option, `words` |
| `chart` | For a picture whose data was read from its drawing. See below |
| `formula` | For a formula. `latex` is the formula without its number, and `tree` its parts with the box and the word index of each sign. `label` is the printed number, with `text`, `key`, `bbox` and `words`. `display` is true for a displayed formula. `rules` holds the lines that were used |
| `image_asset` | For a picture saved with the images option, its path relative to the Markdown file |
| `continues` | The element is completed by the next body element |
| `tight` | The join to the next element completes a word and takes no space |
| `stacked` | The element is a line that follows the line above it in one group, as in an address |
| `contents` | The list item is an entry of a printed list of contents: a title and its page. `text` holds the dots between them as printed |
| `origin` | `native`; `ocr_layer` for invisible text laid over a scanned page by an earlier OCR; or `ocr` for text read from the page image by local OCR. The value `model` is defined for later use and is not produced |
| `evidence` | `layout` (measured from the page), `ruling` (a drawn or scanned grid), `declared` (stated by the file: the bookmarks of a PDF file, or the structure of the other formats), `geometry` (a chart worked out from the shapes of its drawing) or `model` (a table read by the table model of section 4.3) |
| `confidence` | A number from 0 to 1. Embedded OCR-layer elements are capped at 0.8. For an element containing new OCR words, the lowest of the layout confidence and those word scores is retained |
| `words` | Indices into the page's word list. Present with the words option |

A member at its default is omitted: `level` except on headings and on entries of a list of contents; empty `spans`, `cells` and `words`; `rows` and `cols` of 0; an absent `formula`; false `continues`, `tight`, `stacked` and `contents`; false span flags and an absent `link`; a cell `header` that is false; `rowspan` and `colspan` of 1.

`chart` holds:

| Member | Meaning |
| --- | --- |
| `frame` | The drawing with its labels, without the title: `x0`, `y0`, `x1`, `y1` |
| `title` | The printed title |
| `axes` | For each numeric axis: `side`, which is `x`, `y`, `x2` or `y2`; `title`; the `style` in which its numbers are printed; the `low` and `high` ends of its labels; and `log` for a logarithmic axis |
| `categories` | The rows. Each has a `label` and, for names in two levels, a `group` |
| `series` | The columns. Each has a `name`, a `group`, a `kind`, its colour `ink`, one entry in `values` for each category, null where no value was found, and `empty` where there are such entries |
| `confidence` | A number from 0 to 1. It is also the confidence of the element |
| `notes` | Lines printed in the chart that are in neither the table nor the axes |

`empty` says what the null entries of a series mean: `zero_or_missing` where nothing is drawn and a zero would look the same, so that the file cannot tell them apart, or `missing` where nothing was found although a zero would have been drawn. A zero that was read is a value with the `number` 0.

Each value has a `text`, the `number`, and a `source`: `printed` for a number printed at the mark, which is written as printed, or `measured` for a number worked out from the position of the mark. The Markdown puts `~` before the `text` of a measured value; the JSON does not. A label is an object with `text`. With the words option, labels, values and axes also have `words`, and so has the chart itself.

With the words option, `pages` holds for each page:

| Member | Meaning |
| --- | --- |
| `number`, `width`, `height` | The page |
| `words` | Each word: `text`, `bbox`, `font` (index into `fonts`), `size`, `line`, `baseline`, `hyphen`, `origin`, `confidence`, and `hidden` or `rotated` when true. `quarter_turns` gives the clockwise quarter turns of sideways text. `leftward` is true for a word that was rebuilt in a line read from right to left. `reread` is true for a word taken from the careful reading of section 4.1. `scripts` lists raised parts, and with `lowered` lowered parts, as byte ranges. A part that belongs to the raised or lowered part before it has `inner`, which is true when it is raised against that part and false when it is lowered. `behind` is true for a raised part that stands behind a lowered one, or the other way round, and not over or under it. `marks` holds `underline`, `strikeout` and `highlight`. Optional `excluded` records `"no_contrast"`; `"covered"` for a word under a box that is painted over it; `"filled"` for the dots or line of a blank that a form field fills; `"undecodable"` for a word of a font without a usable mapping that local OCR has read instead; `"doubtful"` for a single Chinese, Japanese or Korean character that local OCR read without certainty on a page in an alphabet; `"notation"` for a sign of musical notation; `"repeated"` for the lower one of two copies of a word in one place; or `{"ocr_conflict": n}`, where n is the zero-based index of the retained reading in the same page's word list |
| `images` | Image positions |
| `raster_regions` | Displayed image regions considered for OCR. Each has a `bbox`, a `status` of `unread`, `no_text`, `native_covered` or `recognized`, and a `ruled` flag. The fast cleaner also records the retained image filename as `asset` |
| `regions` | Present when the page structure models read the page. Each region has a `kind`, a `bbox` and a `score`. `order` is its place in the reading order of the page layout model, and `also` lists what else the model took the same place for, each with a `kind` and a `score`; both are present where they apply. A table region also has a `table` with `rows`, `cols` and `cells`; a cell has `row`, `col`, `bbox` and, where they apply, `rowspan`, `colspan`, `header`, `empty` and `words`. `words` lists the words of the cell by their index in the page's word list. It is present for a table taken from the careful reading of section 4.3 |
| `rules` | Straight line segments from the PDF and detected image grids |
| `fills` | Filled rectangles |
| `tones` | The colour of each filled rectangle as a number `0xRRGGBB`, in the order of `fills`. A transparent colour is stated as it looks on white paper |
| `drawings` | Bounds of other drawings |
| `residue` | Present when `parse` drew the page to check it (section 5). It holds the area with marks that the text does not explain, or nothing when there are none |
| `links` | Each link: `rect`, and `uri` or `page` |
| `unopened` | True for a damaged page that PDFium could not open. Omitted otherwise |
| `text_chars`, `bad_chars` | Characters in the text layer, and how many could not be decoded |

`fonts` holds each font's `name` and whether it is `bold`, `italic` or `mono`. A font whose characters were corrected (section 4.1) has the member `restored`, with `by` (`"names"`, `"shapes"` or `"code_page"`), `characters`, the number of characters replaced, and `certainty`, from 0 to 1, the mean over these characters. A character that stayed unread counts as 0. `outline` holds the bookmarks with `level`, `title`, `page` and, where the bookmark has one, the position `y`.

### 3.4 Table records

`librarian records FILE.layout.json [--expect-layout HASH] [--source PATH]` reads one completed parse report and writes `librarian-records-v1` JSON to standard output. `librarian records --schema` prints the schema. The optional check compares the lowercase BLAKE3 digest of the exact input bytes with the supplied value. Obtain the value from a trusted parse receipt. A different parse of the same file may have a different layout digest.

By default the report echoes the declared `source_blake3` and marks `source_verified` false. With `--source PATH`, the CLI streams the supplied file and requires its digest to match the declaration before emitting a report. A true flag means the bytes match. It cannot establish who generated a layout or how accurately it represents the page. Combine both checks when you have the receipt and the original.

The portable version 1 JSON request has an `action` object with `type` equal to `table_records`, the complete layout text in `layout_json` and the optional hash in `expect_layout`. Native and WebAssembly callers share the projection. Preserve the original line endings. The portable request limit applies before the layout limit.

The output can contain sensitive text, amounts and positions. Restrict access as for the input. The report retains page summaries. A cell address consists of the layout digest, page number, table element ID, zero-based row and zero-based column. Each cell appears once at its original anchor with its printed text, spans, geometry and available word references. Read the matching layout for the referenced words. Store the original layout alongside the report.

* `columns` gives each physical column its own position. The trimmed strings in `path` correspond to the addresses in `header_cells`. `inferred_cells` marks associations beyond a printed cell span supported by repeated leaf labels and parent positions or by a dedicated punctuation column. A stack of text above distinct fiscal periods can supply extra heading levels where numeric body rows support it. A short parenthesized footnote after a year remains in the printed label. Repeated measure names at the same offsets under two or more printed periods can supply a further header row, if each period stands about the middle of its measures. Header source is `layout`, `inferred` or `unknown`. Names can repeat. Use the addresses as keys.
* `records` keeps all rows. Header, section, data, total, note, blank and unresolved roles are suggestions. `section_rows` can point to a local section and its outer date. A label alone on its row, in the first column and without bold type or a colon, is a section when the next printed row has figures and a label that does not begin with a lower-case letter. A label that ends in a comma, a semicolon, a dash, a slash, an ampersand or an open bracket is left unresolved. The report flags sections found in this way as `inferred_section`. A separator, unresolved row or total ends the local section. Only a corroborated date panel can span a subtotal. `label_col` identifies a possible first-column label.
* `figures` supplies decimal strings for supported printed integers and numbers with one or two decimal places. A missing zero before the point is allowed. The original cell preserves printed precision. Values with extra places are left untyped. A decimal point and optional comma groups follow English usage. Parentheses and a leading minus denote negatives. A currency sign and parentheses may occupy adjacent cells under one leaf. A single heading cell below several headings, such as a line of units, belongs to each of them, and each column that has a heading of its own above that cell keeps its own figures. An amount that is complete in its cell does not affect the amounts beside it. A complete percentage beside the only complete amount under a heading gives no figure of its own. A currency or percent sign with a single dash states that there is no amount; the figures of the other columns are kept. `parts` lists the source columns, `col` holds the digits and `header` identifies the leaf. Check the printed units, locale, fiscal period, footnotes and scale in the source. The reader applies no multiplier. A dedicated column of closing parentheses can inherit the adjacent numeric heading when each printed parenthesis completes a signed value and all existing header anchors are a shared prefix. The report flags this as `inferred_suffix` and retains the parentheses in their source cells. A detached sign at the end of a row label leaves figures on that row untyped. An absent figure carries no numeric meaning.
* A repeated year series can identify a first-column period label. `inferred_period_label` flags this for review. Check the year against the printed stub, especially where a series crosses a page boundary.
* On consecutive pages with compatible native tables and an explicit continuation caption, `unit_source` can refer to a unit row on an earlier page. Inspect `continued_units` against the original. Look up that page and table element, then use the same physical column index to read the printed unit. `caption` and `current_caption` identify the caption elements in the layout. The local heading path still describes the current page. The projection withholds swap suggestions on linked continuations. Column residuals still describe local sums. No conversion takes place.
* `checks` covers some contiguous blocks of two or more data rows ending in a total. Each residual is the sum of the displayed amounts less the printed total, in hundredths of the printed unit. A unique same-row exchange between comparable year columns can yield a `possible_swap` hint. Rounding, omitted terms, mixed units and nested totals can also cause disagreements. Always check the original page. The reader never changes a value. A balanced check cannot establish transcription accuracy.
* `review` lists reasons for inspection. Inspect the original parse routing and all important amounts even when this list is empty. Sparse rows, repeated headers, units outside the table and cross-page continuations need particular care. Tables missed during parsing remain absent. The following codes are not described elsewhere in this section.

| Code | Meaning |
|---|---|
| `page_routed` | The route of the page is `review` or `vision` |
| `no_cells` | The table has no cells |
| `inferred_headers`, `unknown_headers` | The heading rows were inferred, or none could be determined |
| `inferred_group` | A heading was assigned to a column outside its printed span |
| `header_crosses_body` | A heading cell reaches into the rows below the heading |
| `uncertain_header_span` | A heading line leaves columns without a name, and one of its names stands over several columns or not over the name of its own column. The name may belong to more or other columns than it was given |
| `unresolved_row` | At least one row has no role |
| `total_unchecked` | The rows above a total could not be summed, or it is not clear which rows the total covers |
| `total_disagrees` | At least one residual is not zero |
| `ambiguous_amount` | At least one row holds signs, digits or parentheses that could not be read as one amount under one heading. The uncertain figures are left out |
| `duplicate_header_path` | Two columns have the same heading path from different heading cells |
| `character_count_mismatch` | The parser counted a different number of letters and digits in the file and in the result. The code stands on every table of the report |
| `mixed_units` | The line of units names an exception, such as amounts per share, and the unit of at least one row stays open |
| `inferred_section` | A label alone on its row was taken for the heading of a section |

**Measures beside year series.** Under a Year heading, a bold series name and an italic measure in parentheses can occupy several rows in the first column. For consecutive years, `records` can link each data row to those printed rows in `section_rows`. The table then carries `inferred_period_section` for review. Read the linked cells in order. The original cells retain any footnote.

Under a right-aligned heading, a row label followed by at least two distinct years can identify a header even without a spanning cell. For this inference, each printed year must carry a single letter in parentheses. Two numeric body rows must follow within the next 16 rows. The column path retains the printed note.

The reader rejects unsupported layout versions, inconsistent accounting counters, invalid table references, overlapping spans and exhausted budgets. Limits per report are 128 MiB of input, 500,000 combined row and column positions, 4,000,000 combined column spans and 8 MiB for expanded names including a 32-byte charge per association. Use a trusted digest for integrity. Structural checks alone cannot authenticate a layout.

#### Independent ledger evidence

Use `librarian records FILE.layout.json --check-bands [--expect-layout HASH]` on a PDF layout from `parse --words`. The portable action accepts `check_bands: true`. The additional pass uses the native words in an existing table, continuous vertical rules, a printed header, regularly spaced label baselines and single-word amounts. It requires at least four labels. Ambiguous slots and distant amounts stay unlinked. Missing tables, scans, broken rules, wrapped rows and compound values can leave a table without this evidence.

**Printed schedules.** Run `librarian records NAME.layout.json --check-schedules --expect-layout HASH --source ORIGINAL.pdf` in a shell. Use a PDF parsed with `--words` and the `layout_blake3` from its trusted parse receipt. Both file checks must pass. This command can also take `--check-bands`. The optional `schedule_checks` list is separate from the ordinary tables. Each page has a review list and at most one proposed reading of a ruled heading and aligned native figures. A missing candidate means the reader declined the page. A reading can end early. Check the rest of the page.

**Mixed units.** A shared units line such as `(in thousands, except per share amounts)` can sit under headings with years or dates. Each column whose own heading is printed immediately above that line then has its figures, signed as displayed. A column with another heading, such as the number of a note, gives no figure. Totals below such a shared line are not checked. Where the units stand above the headings, in the first column or once in each column, totals are checked on the printed numbers, because a list adds up in whatever unit it is printed. Amounts and amounts per share in one list are not added. The reader never scales a number and carries no such unit to another page. `mixed_units` is set when the unit of at least one row stays open: the row is not part of a total that adds up, and neither its label nor that of its section says that it is an amount per share or a rate.

A section such as `2022 (restated)` blocks carrying a prior year into that section.

**Printed rates.** For a single labeled row, a percentage in its own headed cell can appear in `figures` with `symbol` set to `%`. For example, `21.00 %` yields `21.00` and `(0.24) %` yields `-0.24`. The reader keeps the percent sign with the digits in the original cell. It never divides by 100, adds these rates into a total, proposes a swap with them or uses them as evidence for a page continuation.

**Checking totals.** A difference in `checks` compares the printed total with the indicated range of rows. An intervening subtotal, section change, rate or unit can make a local sum misleading. The labels decide which rows a total covers. Where they do not, a sum that is right in two or more columns, each with two or more amounts that are not zero, is accepted as well. In any other case `total_unchecked` leaves the figures available without suggesting a swap. A zero difference only describes the selected rows. It cannot certify a statement or identify missing entries.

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

**Dates above grouped rows.** In `section_rows`, an outer date can precede a subgroup. The cell trace treats both links as inferred. This requires bold or italic headings at the start of successive panels, with consecutive years or the same month and day in consecutive years. The panels must share at least two labels with numeric entries and the same final label. A blank, a note or an unresolved row inside a panel blocks the extension. Check `inferred_period_section` and compare the headings with the page.

**Currency placeholders.** A currency or percent sign with a single dash states that there is no amount. It stays in the source record and contributes no figure. The report leaves that row out of arithmetic checks and still addresses the amounts under other headings. An isolated currency sign or an unowned delimiter can still withhold all the figures on that row.

**Reviewing a ruled table.** With `records --check-bands`, `band_frame_conflict` means the frame bounded by vertical rules and the table’s text includes a word center outside the table’s assignments. Check the original page for an omitted row, a detached sign or incidental overlap. Librarian withholds the extra band reading and leaves the extracted records and sums alone. This check cannot see missing tables or omissions outside that frame.

**Paired columns in a ruled table.** Two or more centered group labels can each cover the same two printed subheadings. The native reader keeps those parent spans when full-height rules, repeated headings and aligned numeric values establish the split. An empty strip stays empty. Dashes, ellipses and explicit absence codes such as `N/A` can occupy a known position. They supply no numeric evidence. Each entry must fit its row. An ambiguous label column or an amount split across parentheses prevents this split. If the positions disagree, the ordinary table reader still handles the page. Review the group and row labels before using a value.

Column paths index the shared headings from outer to inner. Word positions, heading indices and slots count from zero. Each row gives its label, any preceding lines on the label side in `lead_in`, and a slot for each column. A null slot has no assigned word. A marker records printed punctuation or a placeholder. Neither implies zero. A small preceding reference can appear under `raised_prefix`. Check it against the source along with signs, unit labels, dates, page breaks and repeated row names. Keep the result private.

The optional `band` object stores same-baseline observations. Each link has `label` and `header` arrays and a single `amount`. All entries are zero-based word indices in the source layout on the table's page. `unresolved` lists unlinked amount indices. `unpaired_labels` lists groups of label indices. `band_unpaired` and `band_disagrees` flag incomplete links and differences from the original associations. A disagreement can include a sign, value or column mismatch even when the words share a baseline. Inspect both readings. These observations establish spatial alignment, which can occur by coincidence. They leave `records` and `checks` intact. The extra check permits up to eight million combined visits to page words and rules, counted once per table.

### 3.5 Records from a schema

`librarian extract` fills a schema from a parse layout with word positions. The library functions are `librarian_core::pointing::extract` for a schema and `librarian_core::pointing::describe` without one. The result has the format `librarian-extract-v1`.

**Pointing.** No value is written by a model. Every value is a run of words of the page or the content of a table cell. A field for which no run has enough support stays empty.

1. The schema is read into fields. The captions of a field are its name, its title and phrases quoted in its description. A quoted sentence with blanks, such as `located ____ miles from ____`, is matched as a whole and each blank is read. A number in a key or a description, such as `box_9b` or `Item 17`, breaks ties between captions that are alike.
2. The words of each page are joined into lines and into runs that wide gaps separate. Each run is compared with the captions of each field. Words that are written alike, common abbreviations, a short list of business phrases that mean the same, such as "Bill To" for a customer, and a table of word vectors of 0.9 MB decide how alike they are.
3. The places where a value can stand are searched for each caption found: after a colon, to the right, below, before, in the same cell or box, and under a heading. An address is recognized by its form. The name of the issuer, the currency and the kind of document have no caption on many pages. For fields with such names, the head of the first page is read.
4. The search in a place looks for print of the kind asked for: a date, an amount, a code, a mark, an address or text.
5. A logistic function of 26 measured features scores each candidate. The weights were fitted on synthetic pages.
6. The candidates are assigned from the highest to the lowest score. A word serves one field only.
7. A list of records is mapped to a table once: the headers of its columns are compared with the names of the fields, and the content of the columns with their types. Columns are also built from aligned lines where the parser found no table. A table that goes on over the next page is followed. When the schema has a field for what heads the columns, such as `year`, `period` or `rate_basis`, and one for the value, a table with a column for each year gives one record per cell. Blocks of captions that repeat are read as records too.
8. A second logistic function gives each chosen value its confidence. It was fitted on synthetic pages, native and scanned, separately for single values and table cells.
9. The value is then converted to the type of the schema. A value that does not read as that type is not given. The printed words are kept beside it.

Each entry of `fields` has these members. A member without a value is left out.

| Member | Meaning |
| --- | --- |
| `path` | JSON pointer into `data` |
| `status` | `found`; `blank`, the caption is printed without a value; `unsure`, the evidence is too weak and the value is withheld; `absent`, no caption was found |
| `printed` | The words as they are printed |
| `page`, `bbox`, `words` | The page, the box in points from the top left, and the indices of the words in the layout |
| `element`, `cell` | For a file without page positions, the element of the layout and the zero-based row and column |
| `caption` | The caption or the path of headers the value was found by |
| `place` | Where the value stands with respect to the caption: `inline`, `right`, `below`, `before`, `cell`, `box`, `address`, `learned` for a value that stands where corrected copies of the form hold theirs, or `heading` for a value from a title or the head of a page |
| `confidence` | The estimate that the value is right, from 0 to 1 |
| `origin` | Whether the words are native text, a text layer or a local OCR reading |
| `offers` | Other runs that the captions point to, with the confidence of each, for a reviewer |
| `review` | Why a person should look at the value, from the list below. Left out where there is no reason |

| Reason | Meaning |
| --- | --- |
| `low_confidence` | The confidence is below 0.8, or below 0.7 for a table cell. Section 7.17 states how many of these values were right |
| `total_disagrees` | The rows of the column do not add up to its printed total. The confidence of the cells of this block is lowered. No value is changed or withheld for this reason |
| `place_disagrees` | With `--learn`: the caption points to one value, and the place that corrected copies of the form use for this field holds another. Neither is given. `offers` holds both |

`tables` lists the tables of the document for which the table records of section 3.4 have a review code. Each entry has the `element`, the `page`, the codes in `review` and the `checks` with their residuals, in the terms of that section. A code there refers to the table and not to a value. `needs_ocr` lists the pages that the parser marks for OCR because their text is missing or cannot be relied on, and that OCR has not read. A value printed on such a page is not found, or found wrong.

A checkbox counts as an answer when a mark is printed or read in it. A pair of printed answers without a mark gives none. An empty list is `null` where the schema allows it.

A layout of a file without positions, such as a Word document or a workbook, is read through its elements, which are set out in lines and columns for this purpose. A PDF layout must have been written with `parse --words`.

### 3.6 Electronic invoices

An electronic invoice states its values as XML. The parser reads the two forms of the European standard EN 16931: CII, which Factur-X, ZUGFeRD and a part of the XRechnung files use, and UBL invoices and credit notes, which Peppol and the other XRechnung files use. ZUGFeRD 1.0 is read as well.

**In a PDF file.** Factur-X and ZUGFeRD files carry the XML as an embedded file. It is found in the list of embedded files and in the entry `/AF` of the catalog, which PDF/A-3 uses. In an encrypted file only the list is read. Its values go to the member `invoice` of the JSON. The Markdown is that of the pages and does not change. Each value is looked for on the pages, and `page` and `bbox` say where it stands. The route of the first page is at least `review` in four cases, and `differences` states each finding:

1. **A value of the data is on no page.** This is checked for the number of the invoice, the amounts of the lines, the total without tax, the tax, the total, the amount to pay and the bank accounts. Amounts are compared in every notation of thousands and decimals, without their sign. Of a party it is reported if no word of its name with four letters or more is on a page, or no line of its address.
2. **The page gives a value another name or another value a name.** The words before an amount on its row say whether it is the total without tax, the tax, the total or the amount to pay. They are known in English, German, French, Spanish, Italian, Dutch, Portuguese and in part in Polish. An amount with two decimals or a sign of a currency whose name does not fit its value is reported. A plain "Total" names nothing, because it can stand for each of them. In the same way, a date that the page calls the date of the invoice is reported if the data have another, and so is a tax number of the same country and form that the data do not have.
3. **A page shows an amount that the data do not have.** This is checked for amounts with two decimals that end at the same place as two or more amounts of the data, above or below them. Sums of the first lines and amounts of the data with tax added are known. Codes and numbers of the data, such as 380 for an invoice, are not amounts.
4. **The sums of the data do not come out.** The lines must give their sum, the sum less allowances plus charges the total without tax, this and the tax the total, and the total less the prepaid amount the amount to pay.

Where the pages have no text to compare, only the fourth is checked. The comparison finds differences. It does not say which side is right. A date is not placed on either end of a period. A due date that differs is not reported, and neither is a quantity or a price of a line.

Measured on 2026-12-29 with `tools/bench/invoices.py`: 250 invoices were printed in the notations of five countries, once right, once right with further amounts, and once with one value changed. All 250 changes were reported, and none of the 500 right pages had a finding. The same tool makes nine kinds of pages after an examination of the reader from outside: 250 of them with one fault each, such as exchanged totals, another date of issue, another seller or a changed tax number, and 250 with a service period, a name in capitals, a charge for late payment and an order date. 247 faults were named. In the other three the seller had another address in the same city, and a line of the address was found. None of the 250 harmless pages had a finding. The pages are made ones. Of real invoices with embedded data only the sample of the French e-invoicing forum was at hand; its data and its page agree, and the parser reports no difference.

**As an XML file.** A file with the extension `xml` is read if it is such an invoice. Other XML files are not. The Markdown has the parties, the lines, the taxes, the totals and the accounts as tables and lists with English names. Each remaining value follows under "Other values" with the names of its elements, so that no value of the file is left out. Files packed into the invoice are treated like other embedded files.

`invoice`:

| Member | Meaning |
| --- | --- |
| `file`, `syntax`, `profile` | The name of the XML file, `cii` or `ubl`, and the identifier of the rules it follows |
| `kind`, `number`, `issued`, `due`, `currency` | The code of the kind, for example 380 for an invoice and 381 for a credit note, and the values of the head. Dates have the form `2026-01-31` |
| `seller`, `buyer` | `name`, `vat`, `address` and `country` |
| `accounts` | The bank accounts to pay to |
| `lines` | For each line `number`, `name`, `quantity`, `unit`, `price`, `tax_rate` and `amount`. `uncounted` is true for a heading or a remark among the lines |
| `taxes` | For each rate `category`, `rate`, `basis` and `amount` |
| `totals` | `lines`, `allowances`, `charges`, `net`, `tax`, `gross`, `prepaid`, `rounding` and `payable` |
| `differences` | The findings named above |

A value that is looked for on the pages is an object with `value`, as the data write it, and, where it was found, `page` and `bbox`. The others are text. Members without a value are omitted.

### 3.7 Digital signatures

A PDF file can be signed several times, and it can be changed after signing. Such a change is appended to the file, so that the signature still holds for the part before it. The parser reads the signatures of a file that has a form, wherever they stand in the form, and answers three questions. Usage rights, with which Adobe unlocks functions of its own reader, are left out.

1. **Is the signed part unchanged?** The digest of the signed bytes is computed again and compared with the one in the signature, and the signature is checked with the key in the certificate of the signer. Between the signed pieces of the file there may be nothing but the signature. Supported are RSA and the curves P-256, P-384 and P-521 with SHA-1 or SHA-2.
2. **When was it signed?** `signed` is the time by the clock of the signer. `stamped` is the time by a time stamp service, whose signature is checked in the same way.
3. **What changed afterwards?** The file as it was at each signature is opened again, and each page is compared with the page of the next state in text and look. `changed` lists the pages that differ from the present file. A second signature changes the look of the page on which it is placed. At most 1,200 page images are drawn for this. Beyond that number only the text is compared.

The parser does not check who the signer is. A name in a certificate proves nothing unless a trusted issuer vouches for it and has not revoked it. Neither is examined. Identity numbers and addresses in a certificate are not taken over. The Markdown does not change.

`signatures`, for each signature:

| Member | Meaning |
| --- | --- |
| `kind` | `signature`, or `time_stamp` for a time stamp on the whole file |
| `state` | `intact`, `broken` or `unchecked` |
| `note` | Why it is broken or was not checked |
| `signer`, `organization`, `issuer` | The names in the certificate |
| `signed`, `stamped` | The two times. The first has the zone that the file gives |
| `permits` | What a certifying signature lets others change: `nothing`, `forms_and_signatures` or `forms_signatures_and_notes` |
| `added` | Bytes that were appended to the file after this signature |
| `changed` | The pages changed since: `page`, and `text`, which is false if only the look changed |

Members without a value are omitted. The routes of the pages name a signature that does not hold, a page whose text changed after any signature, and a page whose look changed after the last one.

Measured on 2026-12-29 with `tools/bench/signatures.py` on 54 PDF files that hold the marks of a signature, 50 of them from the web. The states agree with those of the program `pdfsig` for 50 files. In three single pages cut out of signed files `pdfsig` finds the remains of a signature, but the files have no form any more. In the fourth it does not check a time stamp that the parser finds intact. From the 38 files whose signatures hold, copies were made. With one byte of the signed part changed, 38 of 38 were found. With a sentence added to a page after signing, the page was named in 37 of 37, and the signature was still intact. One encrypted file could not be extended. In the unchanged files the parser reported two changes after signing. Both are real: in one the title of a signed form had been replaced, in the other a registration number had been stamped on the page.

### 3.8 Earlier states of a file

Many programs save a change by appending it to the PDF file. The page then shows the new text, and the old text stays in the file, where others can read it. The parser opens the file as it was before each of the last three such changes and compares the words of each page with those of today, with the words in form fields and notes. At most 3,000 pages are compared. A word that only moved on its page is no change. Text that was replaced in a complete new copy of the file leaves no trace and cannot be found.

`earlier`, for each state with other words, the latest first:

| Member | Meaning |
| --- | --- |
| `bytes` | The state consists of this many bytes from the start of the file |
| `pages` | Its number of pages |
| `changed` | The pages that differ: `page`; `removed` and `added`, the words that stood there then and not today, and the reverse, at most 200 of each; and their numbers `removed_words` and `added_words` |

The Markdown does not change. A page with words that are no longer shown has a reason that gives their number, and its tier stays.

Measured on 2026-12-29 on 598 PDF files drawn from Common Crawl: 171 were saved in this way at least once, and in 14 an earlier state has other words. The same states were compared with the program `pdftotext`. Of 189 states, 185 have the same changed pages. `pdftotext` finds a change in 18 states and the parser in 17.

## 4. Method

The parser has two stages. The first, in `crates/librarian-native/src/parse.rs`, reads the file through PDFium. The second, in `crates/librarian-core/src/layout/`, reconstructs the layout. The second stage performs no file access. It is compiled into the WebAssembly package, but no function of that package calls it yet.

### 4.1 Extraction

For each page the first stage records:

- every word, with its box, baseline, font, size, and whether it is drawn invisibly or rotated. Text that lies wholly outside its own clipping area is not shown on the page and counts as invisible. Slanted type is not taken for rotated text. Where the angle of a letter and the direction in which the letters follow each other disagree by half a turn, the direction decides;
- every image position;
- every straight horizontal or vertical line segment, every filled rectangle, and the bounds of all other drawings, including those inside nested forms;
- every link;
- in a tagged PDF, on a page with a tagged table, the elements of the structure tree and the element that each word belongs to;
- the number of characters that could not be decoded.

Positions are corrected for a page whose visible area is an offset or rotated window on its coordinate space. Words are separated where the file has no space characters but leaves a gap between letters. The gap must be wider than 0.1 of the type size, or wider than 0.25 of it before a comma, a full stop or a closing bracket, and stand out from the usual gap between the letters of its line: by at least 0.12 of the type size in a line with space characters of its own, and by 0.06 in others. A capital after a small letter still begins a word, and so does a part of a line that is not set wide when both parts stand between spaces elsewhere on the page. A word that its spacing broke into letters is joined again. This applies to a line or a typeface with many single letters, where the gaps inside words and between words fall into two clearly separate groups, or where the file has real space characters and the gaps between the letters are even. The joined text must look like ordinary words, a real space is never removed, and pieces divided by punctuation or an operator stay apart. A title typed with a space behind each letter, as in `Z A W I A D O M I E N I E`, is the exception. At least four single letters in a row with gaps of at most 0.6 of the type size are joined when the word also stands elsewhere on the page, or when their pairs are usual in a language, according to the table of letter pairs of section 4.1. A wider gap in the row divides two words. The pairs decide only on a page with at most four such rows, and not for a row that holds only the first eight letters of an alphabet, because grids, scales and keys of answers look the same. A letter that stands more than one type size above or below the word before it begins a new word, so a word divided at the foot of a column is not joined to its remainder at the head of the next. A fraction slash between small, raised numerator digits and lowered denominator digits is transcribed as a fraction with a plain slash. A preceding whole number is separated by a space, as in `12 5/8`. A run of ideographs or kana is divided where its weight or slant changes, because these scripts have no spaces and the style of a part would otherwise be lost. The parts are joined again without a space. The old currency sign (`¤`) next to a digit, or separated from it only by blanks, is printed as the euro sign, because Mac OS gave the code of the one to the other and fonts of such files draw the euro sign. PDFium gives a character outside the first Unicode plane, such as an italic letter of a Word equation or an emoji, as the two halves of its UTF-16 form. The parser joins two halves that share one box, so the character is counted and printed once. A program without a font for such a character draws an empty box for each half. The parser also joins two halves whose boxes have the same size and stand side by side in one line. Word can store such a letter twice for one drawing. The second is left out when it has the same box as the first. TeX and some other programs draw an accent as a character of its own over or under its letter, and some files store a combining mark after another letter than the one it stands over. When the accent is flat, stands within the width of the letter and near its top or bottom, and Unicode has the accented letter as one character, the two are read as that character, and the word is not divided. Over a letter in a font for formulas the accent is read as a combining mark after the letter where Unicode has no such character, as in V̇. This is done on a page only when more than half of the accents on it find such a letter, because older fonts for Indic scripts use the same signs for other purposes. A letter and the combining marks that the file stores after it are written as one character where Unicode has one, and the ring and the stroke of the Thai and Lao vowel am as that vowel. The scripts of India draw some vowel signs before the consonant that they follow in speech. Some files store the characters in the order of drawing. When at least five such signs on a page stand where no syllable can have them, and these are more than half of the signs that are glyphs of their own, every such sign is moved behind the consonants after it, and a glyph for an r without its vowel is moved before the syllable that it stands over. A sign of a TeX font that grows with its formula, such as a large bracket or ∑, is a word of its own, and so is every √. A character that stands wholly above or below the one before it, with the two overlapping sideways, begins a new word, so that the parts of a fraction and the limits of a sum stay apart. The document's bookmarks are recorded.

Charts and maps often paint a label twice in one place, first with a wide pale pen as a halo and then in its own colour. A character painted again at the position of the same character is read once and counted once, with the colour of the later copy. Positions may differ by 0.05 points, and the first copy is looked for among the last 96 characters. After a repeated character, the next one is also taken as repeated when it is the character that followed the first copy and stands within 2 % of the type size of it, because the rounding of the widths adds up along a line. A copy covers at least half of the box of the first character. The equal letters of a ligature, and of any other glyph that stands for several letters, are therefore kept. Letters of one text that follow each other in one box also belong to one glyph, such as a conjunct of Bengali with the same sign twice. A character is new when a box covers the first copy and not the second, because a corrected text often stands on such a box. The rule does not apply to right-to-left letters or in PDF Studio.

**Forms and annotations.** The parser reads text drawn in printable field and annotation appearances. It flattens eligible appearances in memory. An empty or clipped drawing can leave an answer incomplete. It never completes that answer from the stored field value or a note body. A checkbox or radio mark needs an explicit appearance state. The parser skips hidden, nonprinting, password and NoExport controls when flattening. It can still read text printed on the page itself. A redaction annotation or an unreadable annotation survey stops general PDF parsing. Inspect a private Studio project in that case. Keep both Markdown and layout JSON private, since text and images can survive visual covers and no automatic check can certify redaction. Studio keeps an independent survey and does not flatten fields.

**Covered text.** A box painted over a word hides it on the page, but the word stays in the file. Such words are left out of the Markdown, and the page is reported for review with their number. With the words option they stay in the JSON as `covered`. Boxes are filled shapes of the page that are opaque and are painted after the word, and highlights, rectangles, polygons and ink among the annotations when their area shows one even colour. A word is set aside when at least 70 percent of each of its letters lies under the box and the rendered page shows one even colour in its place. This must be the colour of the box, unless something else was painted over the place later. A box that a clipping path cuts off is not seen and hides nothing. It is also set aside when at least 93 percent of its place have the colour of the box, because the rest is the edge of a letter beside it. A place of fewer than 12 pixels proves nothing, so that a visible minus sign is not lost. Where something else is printed on the box, 35 percent are enough, but only if the words printed there have been read. PDFium leaves out a letter that equals one of the last seven letters and stands at the same place in the same font. A date printed on the box over an old date would lose the digits that both have in common. While the letters are read, a text printed on a box over an older text is therefore moved by a tenth of its type size, and its positions are corrected by the same distance. A word that only touches a box stays. Where a box hides words, a drawing under it is not read as a chart: any drawing under an annotation, and under other boxes one whose place shows one even colour that is not its own. The order of paint is checked as a second way to find covered text, which also finds text under shapes that are not boxes. A text object that a later filled path encloses is taken from the page and the page is drawn again. Where such a path is a set of boxes, such as the rules of a table, only a box that reaches the text counts. If nothing changes, and the text shows when the later paths are taken away, its words are set aside as `covered` too. Some programs draw the same letters once more as shapes over a hidden text. If at least 70 percent of the outline of the letters lies within one point of an edge that is seen on the page, and no word is read there, the word stays, and the page is reported for review. A word of which only some letters are hidden stays, and the page is reported for review. If this check cannot be completed on a page, the words are judged by the colours alone. Studio and cleaning jobs with the editorial or the archival pipeline stop in such cases; `librarian parse` and the fast pipeline read the file. A cleaning job with the fast pipeline keeps the notice with the first passage of the page. Invisible text, such as the text of an earlier OCR, is set aside only under a dark box. When such text belongs to a scan, the scan is drawn and compared with it, because an area can be blackened in the image itself while the old text stays in the file.

A dark box that stands in a line of text, beside a word and about as high as the type, is written as `█████`, so that the sentence shows the gap. This does not depend on whether the file still holds text under the box. With local OCR the same mark is written for a black bar in a scan, if it is a full rectangle with light paper on all four sides, and for the stroke of a marker pen. A stroke is ink without a gap that is wider and higher than any part of a letter, at least one and a half times as wide as high and about as high as a line. It counts beside a word, and on a page with such a stroke also where a whole line is black. The ink of a bar or a stroke must end with it, give or take one and a half times the size of the type; the dark edge of a photograph runs on into the picture and is not marked. A label printed on the bar, such as an exemption number, is read as text, and no mark is added.

**Text printed twice.** Some programs print a word two or three times with a small shift, to make it look bold. The copies are set aside as `repeated`. Copies less than a tenth of the type size apart are described under "Words painted twice" below. The rule here takes what that one leaves. A copy must have the same letters and lie on the first word, or be a part of it that lies where these letters stand in it.

**Damaged pages.** A page that PDFium cannot open is kept as an empty page with a picture region over its whole area. It is reported for review, and the pages after it are read.

**Right-to-left text.** A PDF file places the letters of Arabic, Persian, Urdu and Hebrew where they are drawn, and often in an order other than the reading order. On a page that holds such letters, the lines concerned are rebuilt from the positions of the letters:

- Letters whose baselines agree form a line. Letters of a sloping script such as Nastaliq join the line they hang from. The large signs and brackets of TeX are set above the line and hang down from there. They belong to the line at the height of their middle.
- Pieces that belong to one drawn letter, such as a dot stored apart from its base, are joined. A letter drawn twice in the same place is read once. A ligature is written as its letters, in the order that the joining rules of the script allow. Vowel marks follow the letter that bears them.
- Words end at a space of the file or at a gap that is wide for the line. A space drawn on top of a letter does not end a word.
- The signs <, >, ≤, ≥, ≪ and ≫ are drawn the other way round in a line read from the right. Where the font tells which sign is drawn, the parser gives the character for the direction in which the sign is read.
- Each line takes its direction from its own words, from the lines above and below it, and from the page. A line without such letters, for example one of dots and a year in brackets, is read from the right among lines that are when its closing sign stands on the left or its brackets are stored the other way round. Numbers and passages in Latin letters keep their own order inside a line read from the right. In a line read from the left, only the right-to-left passages are rebuilt.
- Brackets and quotation marks are written as opening or closing by their place in the text, because files store them in either form. Where a misplaced blank would make both brackets of a pair opening or closing, the order in which the line has them decides.
- Between two letters that would join but are drawn apart, a zero-width non-joiner is written on a page that uses Persian or Urdu letters, or where the file has a space without width at that place.

A page on which a quarter or more of these words also hold letters of a more distant script, such as Devanagari or Chinese, has a font with a wrong mapping. Its lines are not rebuilt. PDF Studio keeps the order of the file.

**Vertical writing.** Japanese and Chinese can be set in columns that run from top to bottom and follow each other from right to left. Many files store such a column as single characters. The parser joins at least three characters that follow each other downwards, have the same size and stand on one axis, when at least half of them are Chinese or Japanese. Two digits or Latin letters set side by side inside a column belong to it. Each column becomes one word that carries `quarter_turns` 1. Files that store the columns from left to right are put in reading order. When more than half of the letters and digits of a page stand in such columns, the page is reconstructed as a whole in this direction, so that columns become lines, columns with the same spacing become paragraphs, and tiers are read from the top. On other pages the columns are placed as sideways text. Sideways text beside a picture is otherwise taken for the label of an axis and left out of the Markdown; in these scripts only text inside the picture is. PDF Studio does not use this step.

**Fonts that the file does not contain.** PDFium replaces such a font by one of the computer's fonts or by an adjustable font of its own. The adjustable font keeps the shape last given to it. The parser sets it to one shape before each file, so that the result does not depend on the files read before.

**Scanned and mixed pages.** `parse`, the Parse form and the fast cleaner can read raster placements inside a PDF. By default `parse` and the form read those of scanned pages, large ones whose text the file does not hold, and those with the shape of a line of text; `parse --ocr` and the box of the form read other small ones as well. Selectable text elsewhere on the same page is retained. The parser clips placements to the displayed page and joins touching tiles. It considers placements at least 14 points wide and high that cover at least 0.15 percent of the page after joining. It also considers strips: placements 5 to 60 points high and at least twice as wide as high. Word writes each line of a font that may not be embedded as such an image. Small strips that stand under or beside each other like the lines and words of one text are read together. Of the words read in a strip, a line is kept only if it passes the check described below under "Text drawn as shapes and images in slices", so that an ornament gives no text. A small strip without text is not reported. It renders each candidate page once at about 200 dpi, with target width 900–2,600 pixels and maximum height 4,200 pixels. Each region is cropped from that rendering in displayed page coordinates.

| Request | Engine |
| --- | --- |
| `parse`, the Parse form, and the fast pipeline with `processing.ocr` set to `paddle` | The bundled OCR engine when it is installed, otherwise Tesseract when it is installed |
| The fast pipeline with `processing.ocr` set to `tesseract` | Tesseract |

With no engine found, the step is left out; `parse` and the form say so in one line if a file has regions that need it. The Tesseract language is `processing.ocr_language` of the configuration, or `en` when `parse` finds no configuration. Tesseract uses automatic page segmentation and has 180 seconds per region. Each Tesseract process runs on one thread, so that several can run at once without delaying each other.

Crossing horizontal and vertical grid lines are removed from the OCR input and supplied to the table reconstruction. The source crop retains the lines. A visible native reading takes precedence at the same position. It takes the place of a recognized word only when it holds at least half of the width or of the letters of that word. The mark of a list item or a currency sign holds neither, and the word beside it is kept. Matching a phrase can compensate for a shifted OCR box. A conflicting invisible reading can survive in the positioned words as an excluded alternative. The page then requires review. Additional words are added to the page with the origin `ocr` and the engine's score as their confidence. A word that ends its line with a hyphen is marked as a line-end hyphen. The second stage then treats these words like any others, except that text read inside a picture on a page of native text does not become a heading. An engine that fails on a page fails the file. A page that the PDF engine cannot draw keeps the text stored in the file and is read neither by OCR nor by the models.

The bundled engine works in these steps:

1. **Straightening.** When one image, or adjoining images together, cover at least 80 percent of a page that holds little visible native text, the tilt of its lines is measured, up to 8 degrees. A tilt of at least 0.12 degrees that sharpens the lines of text is removed before reading. The positions of the words then refer to the straightened page. The retained crop is the original.
2. **Lines.** The detector finds the lines of text and their outlines. A page with small lines is examined a second time at twice the size.
3. **Direction.** Up to five long lines are read in both directions to decide whether the page stands upright, upside down or on its side. When neither direction reads well, the installed script models read the same lines and the clearest reading decides.
4. **Reading.** A small, quick model reads every line. A line it reads with a score below 0.9 is read again by the larger model. In the other lines the larger model reads only the words that can be read in two ways: those whose best reading leads the second best by less than a factor of 4.5. Its reading replaces that of the quick model.
5. **Scripts.** The larger model covers Latin letters, Chinese and Japanese, and it can read a line of another script as similar Latin letters with a high score. The other scripts are therefore considered when at least a quarter of the text on a page has a score below 0.85, and also when the letters read do not follow each other as they do in a known language. The table of letter pairs described below under "Text without a usable mapping" decides that. Up to eight lines spread over the page are then read by the larger model and by each installed script model. A script model is a candidate when at least half of the letters it reads belong to its own script and its mean score is at least 0.62. The reading with the best score, adjusted for how well its letters fit a language, is chosen, and that model reads the lines again. The new reading of a line replaces the old one unless its score is lower by more than 0.15. The model that last succeeded on the page is tried first. The step is repeated for the lines that remain doubtful, so that a page can hold more than one script. After two trials without a result no further script is looked for on the page. Words of right-to-left scripts are written in reading order.
6. **Doubtful letters.** Where the model sees several letters as possible, the likeliest text of the line is chosen from what the model saw and from the habits of written languages. The habits are a table of how often a letter follows the five before it, counted in public web pages in 43 languages. It holds no words, is part of the program and takes 2.2 MB. Its sources and the way to count it again are stated in `crates/librarian-native/src/ocr/spelling.md`. A letter that the model sees with a share of 0.999 is never changed. A word in which the digits make up a third or more of the letters and digits is left as the model read it, with its signs, so that no amount, date or number is ever completed from habit. The same holds for a number of two or more digits, with its signs, inside a longer word. A single digit gives way only to a letter inside a word, and no letter gives way to a digit. The confidence of the line is not raised. The sign of a section is a special case, because a poor print of it is often read as another sign, such as `S`, `$` or `8`. After `U.S.C.` or `C.F.R.` and before a number such a sign is written as `§` when the model gave `§` a share of at least 0.001 at that place. The score of the letter is then the share of `§`, so that the word counts as doubtful. Elsewhere an `S` or a `$` before a number stays as it was read. Logos, stars and worn signs are often read as a single Chinese character. On a page with at least 40 letters of an alphabet and no word of two Chinese, Japanese or Korean characters, such a character with a score below 0.95 is replaced by another sign that the model saw there with a share of at least 0.05, inside a word also by a letter, never by a digit. Without such a sign it stays as it was read. When it stands alone it is left out of the Markdown and kept in the JSON with its score, marked `excluded`, and the routing report states how many there are (section 5).
7. **Spaces.** A space that the model leaves out is restored where the white gap between two letters is as wide as the word gaps of the same line. The model must have given a blank a share of at least 0.001 at that place, or the gap must be as wide as the line is high. A gap between two letters is also left alone when it is less than 1.5 times as wide as the word gaps and a blank there costs more than 10 bits by the table of step 6. This keeps words whole in type with wide sides, or behind a wide capital.
8. **Unreadable text.** When no model reads the lines tried in step 5 with an adjusted score of 0.62, or when the finished lines have a mean score below 0.6 and their letters fit no language, the page holds a script or a hand that the engine cannot read. Only lines with a score of at least 0.9 are kept. The other lines are left out, counted and reported as a finding (section 5), so that no invented text is written.
9. **Boxes.** Each word receives the box of its ink. Size and baseline are derived from the letters it holds. When only the tail of a comma or of a Q hangs below the line, the baseline is taken from the tops of the digits and the size from the other words of the line or, where there are none, of the neighbourhood. A Chinese numeral one that the model reads between two digits is written as a hyphen.

Tesseract supplies a word box for size and stroke measurements. A separate line-height box supports matching with native words.

**Trace a saved cell.** Use `librarian studio trace-cell PROJECT --revision REV --page PAGE --block ID --row R --col C` to inspect a single table in a Studio project. Read `REV` from `version.revision` and `ID` from the table block in `studio inspect`. Pages start at one. Rows and columns start at zero. For a merged cell, use its upper-left address. The private JSON contains the saved text, source boxes, possible row label, section rows and local headings. A sign and its digits may occupy separate cells. Edits can change these associations. Check the source before relying on a value. The command leaves the project unchanged.

**Reading account balances.** Two labels with a shared left edge can have their amounts in opposite columns. The reader separates them when each label has an amount on its own printed line and leaves the other side empty. Horizontal rules can separate a pair of totals from the previous row. A margin heading beyond a page divider stays in the surrounding text when the table rules stop at the divider.

**Word order inside a table line.** When dividing a line at column gaps, the reader checks that every part contains words in source order. If two gaps point to the same word or the positions run backwards, it leaves the line intact for the rest of the table analysis.

**Consecutive statements.** Librarian checks a proposed grid against visible native text. It can keep separate schedules with distinct headings and different column counts only if they account for exactly the same words. A missing column heading can also be separated from its neighbor when every body cell agrees and the printed amounts support both headings. Some financial statements share column positions across consecutive tables. Librarian can separate them when the page shows a new set of headings between rows of amounts. It also checks for short underlines that cross wider tables and for titles or notes inside a detected grid. If part of a stacked heading has lost its row boundary, the reader uses an intact group of matching labels and the positions of the amounts below. The words in the repaired heading come from the original group. Check the split and the heading paths against the page before using a figure.

**Tabular digits.** A visible native word can contain a painted digit that its PDF maps to punctuation or an unreadable character. For a supported embedded CFF font, Librarian checks all ten named digits against their tabular variants. A reading needs a matching outline and a unique digit at the measured bounds. The parser leaves ambiguous cases alone. With `--words`, `tabular_digits` on the word lists the corrected UTF-8 byte offset (`byte`), PDFium character `index` on that page, original Unicode scalar as an integer (`original`), proposed digit (`value`), page rectangle (`bbox`) and font digest (`font_blake3`). Studio groups these positions in a `tabular_digits` finding. This local check needs neither OCR nor a model. Inspect the printed values before relying on them.

The reader captures the word and insertion byte after deciding whether a space, line break or change in visibility starts a new word. A skipped PDF character or a supplementary character can otherwise change which of two identical symbols receives a digit. The reported byte addresses the corrected UTF-8 word. The source index continues to address the original PDF text layer.

**Fast parsing and selective OCR.** The command `librarian parse` checks visible strokes on qualifying searchable scans. A hidden text layer supplies the words. The measures and decision trees described under Levelling below judge bold and italic type on that layer as on recognized words. Raised digits are not looked for there. The parser can recover bold, italic, underline, strikeout and highlight marks. It keeps the original words, positions, source font indices and visibility flags. With `--words`, an optional `ink_font` index identifies a face inferred from the image. This step uses PDFium and needs no OCR installation. A scan without a text layer still needs OCR.

Use `librarian parse scans.pdf --ocr=selective` for a mix of typed pages and scans. This command-line option uses the same local reader as the other modes. It checks the existing text coverage before reading large raster regions, and it also checks noisy hidden text layers. On text-rich pages it skips small images, except those with the shape of a line of text. A skipped image can still carry text and remain in the review queue. Use `--ocr` for exhaustive raster reading. Use a fresh output folder for comparisons across builds.

For search or speech, use `librarian parse input.pdf --link-labels -o out --create-output`. Markdown keeps visible link labels, printed addresses and inline emphasis. Link destinations remain in the layout JSON. Omit this flag for clickable Markdown. The flag has no further effect on plain text.

The fast layout pass checks OCR blocks in cased scripts with the existing heading classifier. Clear numbered headings and large display titles have separate protection. Text in uncased scripts keeps the existing layout rules. In English OCR prose, two nearby fragments can form one word when their placement, style and dictionary evidence support the join. The original boxes remain separate in the word map.

**OCR lines and spaces.** An upright OCR line can contain words with different ink heights and no measured baseline. For reading order, the parser can fit a common baseline to nearby words on the same observed line. It checks their alignment and spacing and stops at vertical rules. Existing measured baselines and the original word boxes stay intact. The parser uses the original observations when deciding whether to join parts of a word. A turn of the page alone cannot trigger the fit.

Two adjacent OCR words can agree letter for letter with one word in a scan’s hidden text. In ordinary flowing text, the reader checks the two boxes, the original baseline and the printed gap before removing a space. A visible gap also needs support from the local dictionary. Competing word matches, changes of style and vertical rules keep this check from joining the pair. Inside a single flowing cell, the boxes must also touch and the document must contain the whole word elsewhere. The original words and positions remain available for inspection. Reparse to refresh cached Markdown.

A fitted line can overlap another on a tilted scan. When words at the same horizontal position are vertically separate, the parser can keep the original observations apart. It examines physical gaps before testing for ordinary spaces that happen to align across a paragraph. To reject a table on this basis, the parser needs ordinary spacing across every proposed break. It protects ruled and modelled grids, numeric tables and isolated numbers in data columns. A nearby OCR field label such as “Invoice” or “Case” can keep a bare number out of the printed page index. A plausible label on the same OCR line takes priority over a closer word on another line. Inspect the original where a field meets a footer. The parse cache treats this as a new reading.

On a native PDF, the layout pass keeps large words on a shared baseline together across ordinary spaces. It checks for short side-by-side panels and looks for matching titles over plotted values. A vertical column of amounts on its own gives insufficient evidence for a chart. Narrow spaces can still leave two panels in row order.

On scanned pages, a repeated symbol and aligned titles or a larger opener above a related text block can support a heading. A prominent line left out of the outline can keep its emphasis in styled Markdown. Plain output omits that emphasis. Review headings, dates and amounts against the page before relying on them.

In layout JSON the optional element flag `display` marks a large OCR line reclassified by the heading judge. A missing flag reads as false. The renderer applies Markdown strong emphasis to an eligible unstyled paragraph or list item. It leaves source font weight, word boxes and existing inline spans intact. Rust callers using a literal `Element` must initialize `display`.

On ledgers with vertical rules and a header, the parser can use compact row labels to align alternating amounts across sparse columns. This needs at least four distinct label lines, multiple numeric columns with repeated entries and an aligned value for every label. Check the row, column and amount against the original, especially on wrapped entries and partial grids.

The bundled Paddle reader can check a previously confirmed script on later batches of a scan. It allows up to two unsuccessful script searches per raster during recognition. Mixed scripts, short lines and faint print still need review. When the reader has already recognized a continuous currency amount with two decimal places, the spacing pass can keep a narrow gap at its decimal or grouping separator together. Explicit spaces and wide gaps retain the usual handling. This rule does not correct digits or verify the amount.

Use `librarian parse scans.pdf --ocr=multilingual` to check uncertain readings with local script specialists. Install the bundled Paddle reader, Tesseract on PATH, its `osd` data and at least one supported language pack. The parser uses local files only. It can try up to two language packs on an uncertain upright region, so an additional pass can take several seconds. A script guess requires supporting text, word confidence and page coverage. The check rejects severe over-segmentation and loss of high-confidence ASCII digit sequences of at least three digits. A failed check keeps the Paddle reading. Mixed languages, short labels and degraded pages still need review. The option is command-line only. Use a new output directory whenever the installed engines or packs change.

On noisy searchable scans, selective and multilingual OCR can verify hidden text with isolated fragments, broken brackets or unexpected capitals within several words. The reader weighs confidence both by character count and by word on well-aligned pages. It keeps ambiguous numeric conflicts for review. When adjacent OCR fragments on one line exactly reproduce a numeric source token inside its original box, the source stays intact and the fragments point back to it. The layout pass checks titles against other panels, numbered sections, list runs and ruled columns before applying author bookmarks.

The optional script pass uses Tesseract's orientation and script detector on the region after grid removal. A pack must be present in Tesseract's language list. The supported choices are `ara`, `heb`, `ben`, `hin`, `mar`, `kan`, `sin`, `tel`, `tam`, `tha`, `ell`, `rus`, `kor`, `jpn`, `chi_sim` and `chi_tra`. The detector can confuse Sinhala and Kannada. Both readings can compete. The second reader sees the same image, including any errors introduced by preprocessing. A successful reading replaces the OCR proposal for that region before native word reconciliation. Individual script guesses and discarded OCR proposals are not recorded. The detector has a 15 second timeout and each candidate has a 45 second timeout. Tesseract subprocesses use one OpenMP thread. This mode does not enable the table or page-layout models.

The parser retains OCR weight and slant estimates on words. Table cell text omits those estimates. Native font styling, links, underlining, highlights and strikeouts remain available. For searchable scans and pages read entirely by OCR, the parser can recover groups of horizontal rules from the page image if vector rules are absent. It requires a header and repeated gaps between columns on numeric rows.

Selective OCR can read a noisy hidden transcript again on a page with one large image region. Unexpected characters inside words or a high share of isolated fragments can trigger the check, including on sparse scans. The second reading must have sufficient confidence, character coverage and spatial agreement. Exact matches contribute to confidence and reuse their original slots. A numeric source token survives a weak conflicting reading or a proposed merge. The word map links each displaced word to its surviving counterpart. Unmatched source words stay in the text. A rejected reading retains the transcript. Review the source image before relying on disputed text. The bundled OCR reader resets its script preference at each raster. It can reuse that preference within the same raster.

**Routing and style evidence.** The first parse attempt can render a page with 6 to 4,096 words if a raster placement covers at least half the page area, most words belong to a hidden layer and the total area of eligible word boxes is below 1.5 page areas. The image is bounded at 1,800 by 2,400 pixels. The worker skips this additional drawing on retry. Only the style marks and the inferred face are copied from a temporary sample. A bright band behind dark text counts as a possible highlighter mark when the colour clears above and below it. The style pass cannot verify the spelling of the hidden text.

Selective OCR considers a raster placement if it occupies at least 15 percent of the sheet, if it is 5 to 60 points high and at least twice as wide as high, or if the page has fewer than 24 non-excluded words containing letters or digits. The existing coverage check handles hidden transcripts. A large region with at least 120 usable visible words spread over 40 or more of 64 equal tiles also counts as covered. Broken-font checks still run. A signature, caption or typed reply can leave most of a scanned form uncovered. Small labels in figures and text behind dense overlays may require standard OCR.

**Centered group names.** The parser can rejoin a group name that was cut into several cells, or separate several names that were joined, on the first line of a table heading. The second line must name every value column. Each group name must be centered over a unique run of at least two of these columns, and together the runs must cover all value columns. At least one name must stand between two labels of the second line, or two names must have the same sequence of labels below them. Row labels and body cells stay as they were. Tables read by a model, rotated names and headings crossed by a vertical rule are left alone.

**Reach of a group name.** Every heading line above the last one is then checked for names that were read over too few or too many columns. A line drawn under a name gives its columns. Otherwise a name can stand for several columns if it is centered over them and the page shows that it belongs to all of them: it stands between two names or two groups below, it reaches over their neighbours, the same names below are repeated beside it, or it is a period over years. A name without such a sign belongs to the column under it, as "Wine and" above "Spirits" does. The line is divided again only if its names cover the open columns in exactly one way. If columns stay without a name, each name must have one reach only. No name cuts through a group of a lower line. Several names that already share all columns between them, each within its own, stay as they are, and so do two names that each stand over the middle of their own column. Tables read by a model, tables with fewer than three or more than 60 columns, rotated names and headings of more than eight lines are left alone.

**Tables and headings.** Repeated column labels and a regular numeric axis help resolve parent spans. A compact bold block immediately above a table can supply its header when the words line up with occupied columns. A ruled matrix can qualify through dense cell occupancy. Shared row positions distinguish parallel tables. Painted cell boundaries and an underlined amount column can support table recovery when the first pass finds no table. Heading tests use vertical gaps, neighbouring paragraphs, centered lines and list boundaries. The renderer retains emphasis on figure text and run-in labels. A CJK ordinal split at font changes can rejoin across two close word gaps.

**Careful reading.** `parse --ocr=careful` adds a third reader to step 4, for scans that are hard to read. It is a vision model, LightOnOCR 3 with 0.8 billion parameters, which runs on this computer in the `llama-server` program of llama.cpp. It can restore a line that the recognizers read badly, and it can also write fluent text that is not on the page. Its text is therefore a proposal, which the recognizer checks.

1. **Which pages.** A page or image is read if at least one line on it is doubtful. A line is doubtful when its score is below 0.9, or when a word of three or more letters holds a letter with a score below 0.4.
2. **Reading.** The whole page is shown to the model once, with at most 2048 pixels on its longer side. The model writes out the text in blocks and states the position of each block. Formula marks in the answer are written as plain signs, and the bar of a fraction as `/`. The reading ends early when the answer repeats itself, and the last 4,000 bytes, which hold the repetition, are dropped. It also ends when the answer exceeds a length that follows from the length of the printed lines, with a limit of 9,000 tokens. The blocks finished by then are used.
3. **Matching.** A line belongs to the block that covers at least 40 percent of its area. The letters of the lines of a block are aligned with the letters of the block, and each line receives its part of the text. In a table each line receives the part of a cell that is most like it, if 60 percent of the letters agree. A block is refused if the recognizers were sure of at least 12 letters in its lines and fewer than 80 percent of these agree with it. Blocks with lines that one of the eight script recognizers read are also judged together over the page: if these recognizers were sure of at least 50 letters and fewer than 95 percent agree, none of their lines is changed. The model is weaker in some of these scripts than the recognizers are.
4. **Check.** The recognizer that read the line gives a probability for every letter at every place of the line. The proposed text is laid over these probabilities along the best path. The evidence for a word is the mean of the logarithms along the path per letter.
5. **Words.** A word replaces the earlier reading if its evidence is above -2. From -2 down to -4 it is taken only where a letter of the earlier reading had a score below 0.85. At -4 or less, where the image contradicts it, it is not taken, and the earlier reading stays. A word whose letters the recognizer all read with a score of at least 0.97 is not replaced, so that a spelling mistake in the document stays. A word that the model left out stays if it holds a digit or more than one letter. Any other fragment, for example a stray stroke, stays if its letters have at least 0.85. In scripts that are written without spaces each letter is decided by itself, and the scores of the three letters on either side count with it.
6. **Confidence.** An accepted word has the confidence exp(evidence / 4). A word with digits has at most the probability of its weakest digit, because context does not help the model to read a number. With the words option the word carries `reread`. A word that stays keeps the scores of its letters. A word with a low confidence can be fluent and still wrong, and should be compared with the page.

One server is started for a run and is shared by the workers and by the careful reading of tables in section 4.3. It listens on a private Unix socket, has no network function and ends with the run. A server that stops is started again at the same address, and the request in hand is sent once more. A server that stops three times in succession within 20 seconds of its start is given up. A file for which the server does not answer fails with that reason. The option is available on macOS and Linux.

**Levelling.** The words the engine read as one line are placed on one baseline. The slope of the lines is measured across the page, and the remaining bend of a warped or unevenly fed sheet is taken out of the positions, so that parts of one row meet at the same height. When a scan carries invisible text from an earlier OCR, the words read from the image take their position from the image. An invisible word confirmed by the reading takes that position too.

Bold and italic type in the image are measured. The width of the strokes, their density, the slant that aligns them and the size of the type are taken from each word and compared with the words of similar size, with the whole page and with the rest of the line. Decision trees judge these measures, and neighbouring words of a line support each other. A page with fewer than 20 measurable words is not marked. Up to three digits, or the ending of an ordinal such as "25th", are recorded as superscript when they are small and stand clear of the baseline of the word or line. Lines drawn under or through a word mark it as underlined or struck out. A line through a word must also cross the white gaps between the letters, over at least 12 percent of its length. The strokes of heavy type that have run into each other do not count as a line.

**Fonts that name their own letters.** Some files give a wrong character for a letter that the embedded font itself names. A digit whose glyph is called `two.tnum`, for example, can be stored as a quotation mark. The parser compares the extent of each drawn character with the extents of all glyphs of the embedded font and so finds the glyph that was drawn. Names and outlines are read from TrueType, OpenType, CFF and Type 1 font programs. The name of the glyph is read by the rules of the Adobe Glyph List: the part after the first full stop is dropped, and an underscore joins several characters. Without a usable name, the Unicode character table of the font is used, and a glyph that has no entry there either takes the character of another glyph with the same drawing. A character that agrees with the font, or is a usual equivalent such as a plain hyphen for a dash, is kept.

A character is replaced only in two cases. In the first, the font agrees with the text of the file for most of its glyphs, and it draws the character in the file differently from the glyph on the page, or the file gives no usable character. A character of the ASCII table is not usable for a glyph that the font names as a letter of a script at U+0590 or above, and such glyphs do not count against the agreement. In the second, the font contradicts the file for most of its glyphs, and at least nine tenths of the affected characters are letters or digits in the font. The file must also show that it has no usable text for the font: at least nine tenths of these characters are punctuation or other signs in the file, or at least a fifth of the affected glyphs, and no fewer than three, are stored as control codes. The words and their positions come from the file as before; only where a blank is replaced, the words beside it become one. The font is listed as `restored`, and the page carries a routing reason. A bracket that is the mirror image of the one in the file is not a disagreement, because PDFium exchanges brackets in text that runs from right to left.

The names are checked before they are used. Many letters, digits and signs have the same number of separate parts and enclosed holes in nearly all typefaces: `i` has two parts, and `8` has two holes. The parser counts them in the outline of each glyph. This is not asked of a glyph to which the font also gives a digit of the Arabic scripts, because the Persian zero is a dot and the Persian eight has no hole. A ligature such as `ffi` must stand on the line and show one upright stroke for each of its letters. It also looks for the same outline in the other fonts of the document whose names and text agree. In the first case above, the glyphs for which the font and the file agree count as confirmed as well. The font is read by its names only when more than half of the glyphs that can be checked are confirmed and no replacement is contradicted. A replacement is contradicted when

- the outline has another form than the new character,
- another font of the document has the same outline for a different character,
- the font's own outline of the character in the file cannot be read completely or has the wrong form,
- the ink on the page shows the character in the file,
- the character in the file and the new one both belong to a script of India or its neighbours, where files exchange a vowel that is drawn early with its consonant to keep the order of speech, or
- in the first case, the file has a letter or digit that could be right and nothing else confirms the new character. A Latin letter in place of one from another script does not count as such.

A font with a contradicted replacement is left as the file has it.

In the first case, a character in the file that could be right is replaced only where the page shows the new one. The ink at the place of the character is compared with the outline of the new glyph, and their correlation must be at least 0.9. Type and pages that are turned by quarter turns are compared in the same way. Without such a place, for example where type is slanted, that character stays as the file has it. The extent alone is not enough here: when a file supplies replacement text for a drawn passage, PDFium divides the passage into equal boxes, and such a box can have the extent of any glyph. A blank in the file is replaced only by a letter, a digit or a mark, because blanks also stand for the dots that lead to a page number, and only beside another drawn character, because a blank can be the replacement text of a whole drawing. The largest opening bracket of TeX has the code of a blank in the font for large signs, and there it is read also where it stands alone. Several characters that stand for one glyph, such as a letter and its combining accent, are left as they are.

Some files store the code of a letter at a fixed distance from the right one. When at least three confirmed replacements have the same distance, and no second distance is shared by three, a character for which the font alone was not enough is replaced as well if the same distance leads to the character of its glyph.

The faces of a font collection can share their outlines and give them different characters, as Cambria and Cambria Math do. The parser reads the character tables of all faces that share the outlines of the first.

Two glyphs can have the same extent, such as `6` and `9`. The parser then renders the place on the page and compares its ink with the outlines of both. The ink decides only when its correlation with the better outline is at least 0.9; a scan that covers the text of the file does not reach this. A mark for a lost character, such as U+FFFD, can stand for several glyphs of one extent. Each of its places is therefore read by itself, and what one place shows is not carried over to another. When one of the glyphs has no known character, a usable character in the file is kept unless the ink shows the other glyph. A character that stays undecided is printed as `�` when the font contradicts the file for most of its glyphs, or when the font draws the character in the file differently. In a font that contradicts the file for most of its glyphs, a glyph that is not found in the font or has no usable name is printed as `�` as well. A character that could be right is kept in these cases when every contradicted character of the font is a control code or has no meaning, because the file is then right wherever it gives a character at all. The page then receives the `ocr` tier with the position of the word.

**Names outside the public lists.** The formula fonts of TeX, the two symbol fonts of the American Mathematical Society, the Mathematical Pi fonts and the symbol fonts of two publishers have names such as `summationdisplay`, `H11002` or `C0`, which stand in no public list. Without a table in the file the text has only the code of the glyph, for example `X` for ∑. The parser has a table of these names. A character of the file that is no bare code is kept. The fonts for signs that grow with a formula give `∪` for the sign over a series of sets, and the parser writes ⋃. One exception is the ǫ that Ghostscript has written for the ϵ of TeX. Another is the letter phi. TeX and the public list of names use the same two names for its upright and its round form, but the other way round, so in the fonts for formulas the height of the drawing decides between ϕ and φ. A stroke that a formula draws through the next sign becomes one character with it, so that `=` with a stroke is read as ≠.

**Alphabets of mathematics.** TeX draws ℝ, ℒ and 𝔤 with fonts of their own, in which the glyphs have the names of the plain letters. The parser knows these fonts by name, for example `MSBM`, `CMSY` and `EUFM`, and gives their letters the characters that Unicode has for them. In a formula such letters are written with `\mathbb`, `\mathcal`, `\mathfrak`, `\mathbf`, `\mathsf` and `\mathtt`, bold ones that LaTeX has no command for with `\boldsymbol`, and the italic letters of mathematics as plain letters.

**Cambria Math.** Word sets formulas in this font. Files that use it often give a blank, a wrong letter or the number of the glyph for a letter or a bracket. The glyphs have the same numbers in every version of the font, and files keep them when they leave out glyphs. The parser has a table of the letters, digits, brackets and signs by these numbers. It is used when the font has at least 4500 glyph numbers and no more than one fifth of the letters that can be checked have another shape than the table says. A character that agrees with the table stays as it is in the file. A letter that the file holds twice for one drawing is printed once. Word also gives some letters a second text for programs that read a page aloud. PDFium leaves these letters out when that text has only characters beyond U+FFFF. On an upright page with such characters the parser finds the letters in a second copy of the file, in which it has taken this text off, and puts them back where they are drawn. A letter that lies under a box that hides words is set aside as `covered`.

**Equation fonts of Hancom.** The word processor of Hancom, which is common in Korea, sets formulas in the fonts HyhwpEQ and HancomEQN. Their letters, digits and signs have private codes from U+E000 to U+E105, and the files give no other text for them. The parser reads them by a table of these codes. The line of a fraction or a root is a letter of the same fonts (U+E06D). It is no text, and the parser adds it to the drawn lines of the page. A code that is not in the table stays as it is.

**Thai marks with private codes.** Thai fonts keep raised and shifted forms of the tone marks and vowels at private codes, U+F700 to U+F71A in fonts of Windows and U+F884 to U+F89E in fonts of the Macintosh. The parser prints the ordinary mark when a Thai letter stands within three characters.

**Order of Thai and Lao marks.** These scripts set vowels and tone marks over and under a letter. Many files, among them those of Word, store such a mark behind a later letter, and PDFium reads the gap that this leaves as a blank. When the letter before a mark does not stand under or over it, the parser puts the mark behind the letter that does, if there is one on the same line within eight characters. Vowels come before tone marks. A blank without ink beside a mark is dropped when the letters on both sides of it are less than 0.3 of the height of a letter apart. The ring of the vowel am and the long a behind it are written as the one character `ำ`, also where the font has the ring under the code of the blank. Some files of Word give the glyph of the long a the code of `ำ` everywhere. It is read as `า` when it has no ring before it and rises no higher than the consonants beside it.

**Letters without a name.** A font can hold a ligature, such as `ffi`, that neither the font nor the file names. The parser puts the ligatures and letters with the same number of upright strokes into the words of the page. One is used if it makes known words of at least half of them, two words or one of seven letters, and four times as many as any other. Known are the words that the page holds elsewhere and the English word list.

**One font file, two encodings.** Two fonts of a document can share a font file. One of them can have the right text while the other has only the numbers of its glyphs. When a page has a second font with the same font file, the parser compares up to 40 of its characters with those that the first font has for the same glyphs. If three or more differ, and more than agree, the two are checked and read separately.

**Numbers instead of characters.** Some files hold only the numbers of the glyphs, and their fonts have no names or character tables. The parser recognizes this when at least five glyphs, and nine tenths of them, stand under their own number, and a third of those that can be checked are not what a character with that number looks like. Many fonts put the characters of the keyboard in the same order, from glyph 3 on. After glyph 97 they follow either the character set of the Macintosh or Latin-1. An order is used when no glyph contradicts it by its parts, its holes or the reach of a letter below the line. Where the remaining orders differ, or no order fits, the parser prints U+FFFD.

**Fonts of pictures.** Fonts such as Wingdings, Wingdings 2 and 3, Webdings, ZapfDingbats and Symbol draw pictures or Greek letters under the codes of ordinary characters, and a file often gives the code instead of the picture: `l` for `●` or `W` for `Ω`. Icon fonts such as GLYPHICONS and FontAwesome do the same. The font is known by its name. A character that the font has no picture of is taken as a code and replaced by the picture at that code. A character that the font can draw, such as `✓` or `±`, is kept. The parser's tables have a character for every picture of Wingdings, Wingdings 2 and 3 and Webdings. A picture of another font without a character in the tables keeps its code in the private-use area. In a font of any name, a character that is lost or in the private-use area is read as `•` or `▪` when its outline is a filled disc or square that stands above the base line. The letter `o` of a monospaced font is read as the bullet `◦` when it stands alone at the beginning of a line and the next word is in a font that is not monospaced. The letter `ξ` of the Symbol font is read as the bullet `•` when it opens a line and more than twice its width separates it from the next word. In any font, the private codes of Adobe's glyph list for the parts of large brackets, for `©`, `®` and `™` and for old-style figures are replaced by their characters. Fonts of icons are left out, because they use the same codes for pictures. The Thai fonts of Windows keep their shifted marks at private codes of their own. A glyph that has only such a code in the font is read as the ordinary mark.

**Musical notation.** The fonts of music programs, such as Maestro, Opus, Petrucci and Emmentaler, draw notes, rests and clefs under the codes of letters. The font is known by the beginning of its name, and it is taken for one of notation when at most a tenth of its words hold three different letters in a row. A font of any name is taken for one when it sets at least 40 words and two fifths of them hold nothing but the codes of notes, such as `œ` and `˙`. Its signs are not printed as text. They stay in the JSON with `"excluded": "notation"`, and the routing report counts them. On a page with at least 12 such signs, the lines beside them are taken for those of staves and are not used to build tables. Titles, words below the staves and the names of chords are set in other fonts and are read as usual.

**Words painted twice.** Some programs draw a heading once more beside itself, and some files hold the whole text of a page twice. Two visible words with the same text and size whose edges are all less than a tenth of the type size apart are copies. The upper one is read. The lower one stays in the JSON with `"excluded": "repeated"`. A copy that lacks the quotation mark or another sign before or behind the word is a copy too, and the one with the sign is read. A word is taken for bold when its copies are between 0.005 and 0.05 type sizes away, because they thicken its strokes.

**Blanks with ink.** A file can give a blank for a printed letter. When the font does not name the glyph and its outline is at least 0.3 of the type size high, or is a stroke between 0.12 and 0.5 of the type size above the base line and at least 0.25 wide, as a minus sign is, the parser prints U+FFFD in its place, so that the loss is visible and the place can be read by OCR.

**Fonts without names.** Some subset fonts carry neither names nor a character table, and the file gives wrong characters for them. The parser then looks at the shapes. The outline of each glyph is drawn into a grid, and a small neural network gives the likelihood of each of 452 characters. When at least five glyphs, and at least as many as agree, clearly show another character than the file gives, the font is solved like a cipher. For each glyph the likelihoods of its shape, the letters that stand beside it in the text and the order of the glyphs in the font are weighed together. The order counts because most programs number glyphs in the order of the characters. The costs of letter pairs come from tables for 51 languages, and the language that fits best is used. When only some characters of a font are lost and the others agree with their shapes, only the lost ones are read.

A character found in this way is printed only when it passes three tests. Its certainty is at least 0.9. A round or upright shape that may be a letter or a digit, such as `o` and `0` or `l` and `1`, needs another witness than its shape. The characters beside it are one. Its width is another, when the other digits of the font share a width that most of its letters do not have. A digit must have that width and must not stand mostly beside letters. In a font without such a width it must stand mostly beside digits. A letter must have another width and must not stand mostly beside digits, or it must stand mostly beside letters. The glyphs are then drawn as lines in an order that spells nothing, and the text recognizer of `--ocr` reads them back. It must see the same digit in both lines, or the same letter in at least one. The recognizer is used here even without `--ocr`, when it is installed. When it is not installed, digits are not confirmed. A character that fails a test is printed as `�`, and the page receives the `ocr` tier with the positions of the words.

**Text without a usable mapping.** Some files map the letters of a font to wrong or private characters, and the font does not name them. The parser recognizes such a font by the characters it yields: more than one in seven has no meaning, or many words lack vowels and hold symbols between letters.

The letters of each font are also compared with a table of letter pairs. The table holds how often one letter follows another in the words of 111 languages, counted in public web pages, and a limit for each script. It is part of the program and takes 133 KB. Its sources and the way to count it again are stated in `crates/librarian-native/src/parse/fluency.md`. Each distinct word counts once. A word of Latin and Cyrillic letters is written in one of the two first, if all its letters have the same look there: many texts take a letter of the other alphabet where a keyboard lacks one. A font whose words fall clearly below the limit, with at least 40 letter pairs to judge by, does not spell words of a known language. When its characters are those of the Western code page of Windows, the Cyrillic, Greek, Central European, Baltic, Turkish, Thai, Georgian, Armenian and Vietnamese tables and the keys of Bijoy and Kruti Dev are tried. When they are those of the Macintosh, its own Greek and Cyrillic tables and those of Windows are tried. A result is taken only when it reads as a language. A font with too few letters to judge by, such as that of a headline, is read with the table that another font of the file was read with, if this leaves no sign between two letters and at least half of its words with letters beyond ASCII cannot be right as they stand: they have a sign between two letters, or three or more letters of which every one has a code beyond ASCII. Vietnamese typefaces whose names begin with `VNI-`, `VNT-` or `.Vn` are read with the table of their maker when the words then fit the letter pairs better, and those of the second kind whose names end in `H` have capitals for small letters. Many Bengali and Hindi files are set in typefaces that draw their letters under the codes of Latin letters: those of Bijoy, whose names end in `MJ`, and Kruti Dev and DevLys. Their keys are read with a table, and the letters are put in the order of speech, because the files hold the short i and the hook of an r in the order of drawing. In some Kruti Dev typefaces the curly quotes stand for other letters than in the rest. Both readings are tried, and the one that fits the letter pairs better is taken. The font is then listed as `restored`, and the page carries a routing reason. Otherwise the words stay as the file gives them, and the page is reported (section 5).

With local OCR, a font whose words look unusual is also tested. Such words hold symbols between their letters, change case within the word, lack vowels, belong to a script that PDF files often store incorrectly, such as Arabic, Devanagari or Thai, or do not spell a known language. Up to eight of its longest passages are cut from the rendered page, read by the OCR engine and compared with the text in the file. The font is taken as wrong when less than half of the characters agree, or less than four fifths when the reading has a score of at least 0.8. A passage that the engine reads in a different script than the file declares does not count. When at least four fifths agree, the font is taken as right and is not reported. A page on which more than a quarter of the letters belong to a script that no installed model knows, in a font that reads as a language, keeps its text. Otherwise, with local OCR, a page is read from its rendering when at least 12 letters or digits come from such a font, or when more than 2 percent of its characters, and at least 12, cannot be decoded. The page is also read when at least three signs inside its lines, such as a minus sign, cannot be decoded. The original words are kept as `undecodable`. When the reading yields less than a third as many words, it is discarded and the original words stay.

Some mathematical fonts store `=`, `+`, `(`, `)` and `[` as `¼`, `þ`, `ð`, `Þ` and `½`. When a document has such a font, these signs are restored without OCR. A document that spells words with `þ` or `ð` is left as it is.

**Text drawn as shapes and images in slices.** With local OCR, groups of letter-sized shapes that stand in lines are read from the rendering like an image. A line read from shapes is kept only when its letters vary and its score is high enough for its length, and when at least one line of the region is certain, so that ornaments and icons are not taken for text. A reading that overlaps printed text is dropped. A single filled shape is also read when it is at least 2.5 times as wide as it is high and holds at least four outlines, as a title drawn in one piece does. A page that is stored as more than 5,000 image slices is read as one image.

**Styles in the file.** Weight and slope come from the font's name and description and from the outlines of its letters: a font is also bold when its strokes are wide for its size, or clearly wider than those of the main font of the same family. The family is known by the name. A name that a printer driver or a converter made up, such as `F3` or `TT287t00`, says nothing about it. The parser then takes the name that the embedded font has in its own name table, as the files of Microsoft Print to PDF have it, and lists the font under that name. If there is none, the strokes alone decide. Several embedded fonts of a file can carry one name. They are kept apart when their strokes or their slope differ. The first letter or digit of a word decides its style; a small number in front of the word, such as a note number, does not. Raised and lowered characters are recorded as superscript and subscript. A lowered part of a word can be up to 24 characters long when it stands directly behind a letter, a digit or a closing bracket, as in `T<sub>room</sub>`. Every other raised or lowered part has at most three letters. The raised number that opens a note is separated from the first word of the note. In Markdown they stay inside the marks of the text around them, as in `*(1<sup>st</sup> request)*`. A part with a further mark also stands inside, as in `**not *yet* due**`. Where a line break of the page is kept, each line has marks of its own. A thin line under or through a word, a coloured band behind it and the markup annotations of the file give underline, strikeout and highlight. In Markdown an underlined link is not marked as underlined; the JSON keeps the mark. A fraction bar is no underline of the part above it.

### 4.2 Reconstruction

The second stage applies the following steps. Most thresholds are proportions of a quantity measured on the document, such as its body type size or its line pitch, or of the page. A few are fixed lengths in points or fixed counts: for example, an image smaller than 14 points on a side is ignored, and a rule is at most 1.8 points thick and at least 2.8 points long. No threshold refers to a particular test document.

Some decisions are made by decision trees that were fitted to pages marked by people. They are part of the program, in `crates/librarian-core/src/layout/trees/`, and take 1.0 MB. Each takes 30 to 128 measured properties, such as gaps, alignment, type size, weight, neighbours and rules, and returns a value between 0 and 1. They compare and add numbers and use no model runtime, so the same page gives the same result on every run. They are not used on a page where more than half of the words were read by OCR or that carries hidden text of an earlier OCR, nor on a page read by the page structure models of section 4.3, where the models decide; the tree for headings is used there as section 4.3 describes.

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
3. **Pictures.** Images are grouped into picture regions. An image covering 60 percent or more of the page is recorded as a background picture. Words that local OCR read in a smaller image stay with the picture, at its place, if the page also has at least eight visible words of its own. This does not apply if the file prints words of its own over the image, if a table was found in it, or if it holds more than 25 words and they cover more than 12 percent of it; then the image is a background as well and its words are laid out as text of the page. An image with a figure caption is always a picture. A cluster of type much smaller than body size is taken as the content of an illustration. Groups of drawings form vector figures. A single shape that encloses running text is a panel or frame, not a figure, and is ignored. A line of text is never divided by the edge of a figure. A drawing whose edge mostly crosses running lines, such as a watermark, is ignored.
4. **Captions.** A line that begins with a word for "Figure" or "Table" and a number is a caption anchor. The words and their abbreviations are known in about 25 languages, among them English, German, French, Spanish, Portuguese, Italian, Dutch, Polish, Czech, Russian, Greek, Turkish, Chinese, Japanese and Korean. A number followed by a closing bracket that was opened before the word is a reference and no caption. A ruled grid smaller than a quarter of the page whose nearest caption, within six body sizes above or below, is a figure caption is treated as a picture.
5. **Ruled tables.** Line segments are merged into strokes. A border can also be a slim filled box, or the edge of a shaded cell: filled boxes in rows and columns, or stripes that alternate with blank rows, give the edges of cells. Pieces of one colour that touch are one surface, padding belongs to its cell, and white on white, highlighting behind text and bands across the page are left out. The underline of a link, or of a few words in a line, is no border. Frames around single cells with a small space between them, as web pages print them, form one grid. Where borders are drawn one cell at a time, the points at which they break mark the cell corners. Borders that break at the same position are joined into one grid when a drawn line crosses both or when their extents agree without evidence of separate frames. A rule ending at one boundary and restarting at another can separate two tables with identical columns. Aligned printed rules above and below can establish the width of a unit row whose breaks occur only in the value columns. Borders that run past the last drawn line to a common end close a row. A partial horizontal rule where new column borders begin defines the width of a group heading. Breaks in adjacent vertical borders leave the neighbouring cells spanning both header rows. Cells not separated by a line are merged. Tables with horizontal rules only take their columns from the text. A band with drawn column borders can contain several records. A repeated numeric baseline shared by a second compact column establishes a row when the other words align. A group label with no measurement can take its own row when dotted leaders on other labels line up with repeated numeric tracks. Wrapped headings and spanning cells keep their original structure. Conflicting alignments are reported for review. Where borders break but no line is drawn, there is no column if the text runs through that place. Rows that stand between two lines are separated when their entries line up in every column. A grid is solid when lines or shading that can be seen cover at least 60 percent of the borders between its cells in both directions. A solid grid with two rows and two columns is always a table, also on a background picture. It takes in the outer rows and columns that its lines leave open: rows closed by shading, column names directly above the top line, and rows and columns of the text table at the same place that fit its columns or rows. Running text beside the grid stays outside. If entries beside most of its rows remain outside, or amounts of two columns share its cells, the lines frame only a part of a table and the table from the text is used. In a cell that spans several columns or rows, a sentence stays whole, and separate values go to their own columns or rows. A column of currency signs is joined to the amounts beside it. On a page where the decision trees apply, a grid whose words do not look like a table is dropped. A single band between horizontal rules with a nearby numbered table caption remains eligible for the alignment check, which can recover a form with a blank response column. A grid gives way to the table found from the text (step 6) when that table holds more words. A grid with horizontal rules only gives way when the tables found from the text hold nine tenths of its words. A grid whose cells each hold several values one above the other also gives way. A grid whose lines of text mostly run across its full width is ruled writing paper and is read as paragraphs. A second header band with an empty row-label cell and parenthesized measurement units qualifies the column labels above it. A group heading can span product columns. The parser keeps the bold names beneath it as column headers when they occupy individual columns and the next row uses regular-weight type for its values.
6. **Tables found from the text.** On a page where the decision trees apply, each line is cut into pieces at its wide gaps, and the pieces that look like parts of a table are gathered into fields, line by line. A piece that lies inside the area of one field belongs to that field. The columns of a field are the white gaps that run through its lines. Lines that continue a row are joined to it, the lines of the column header are marked, and a header that stands over several columns spans them. A header includes a narrow column when the label or its underline covers the centre of that column. Beside stacked group headings, a single label in the first column with blank header cells above and below spans the header rows. Where the lines of a header are repeated word for word further down, a new table begins; where they are repeated side by side, the tables are separated. A list of titles beside page numbers is not taken for a table. A field is used only when the finished table holds each of its words once; otherwise it is left to the next step.
7. **Displayed formulas.** Outside tables and pictures the parser looks for the lines of fractions and roots, for large signs such as ∑ and ∫, and for braces over or under a term. A line counts as a fraction bar only with evidence beside or around it, because an underlined text above another line looks the same. The evidence is a sign such as = or + that stands beside the line at its height. The parts over and under the line can also give it, when they hold no word of a language and at least one is a letter of a mathematical alphabet or font, a single italic letter, or a sign between two letters or numbers. A line inside a fraction that was accepted is accepted with it. All other lines leave the text as it is. The parts are put together from the smallest line to the widest as fractions, roots, limits, brackets, raised and lowered parts. A raised or lowered part goes to the letter before it, also when the file has it in one word with what follows; a smaller one goes to the raised or lowered part before it. Where raised and lowered letters stand one behind the other, as the indices of a tensor do, their order is kept: `R^{\mu}{}_{\nu}`. Powers, charges and primes are written over a lowered part in any case. A number in brackets at the margin is the number of the formula and no part of it. Where the lines of a derivation or several numbered formulas stand so close that their fractions touch, each line is a formula of its own. A line without a fraction, a root, a large sign or a number needs the evidence of a formula as well. A line without a number stays text when it begins and ends with words, when it begins with a word and a comma or with words up to a colon, or when a new sentence begins in it. So does one with a word in it that begins at the same place as the line of text over or under it, at the distance of lines of text. So does everything whose parts of full size do not stand on one line after the fractions and limits are put together, such as a matrix or a list of cases: their order from left to right is not the order of the formula. Single words in a formula, such as "for all", are written inside it with `\text`. The large signs and brackets of TeX are told from letters by their place, because they hang from the line on which they are set. A group is written as a formula only when everything in its area has a place in it. A bar over a letter, an accent that is wider than one letter, a word of another line between its parts, a second line under a limit, a mark under or over another sign than those with limits, half of a fraction, a bracket that is closed neither in the row nor in the formulas next to it, a bracket drawn as a shape, letters printed over each other, a sign at the end of the row, a bar typed as a row of dashes or a sign without a character leaves the group as text in reading order. A group whose letters are all smaller than 0.76 of the text is an exponent of something else and stays text as well. So does a character that no formula uses, because it comes from a font whose signs have the codes of letters. Such a group with a fraction, a root, a large sign or a number is listed in the routing report for review.
8. **Regions.** One or two lines in the top tenth or below 0.88 of the page height are its head or its foot when a blank of at least 1.8 type sizes sets them apart from everything else. The blank must be 1.5 times as high as the next one if a single line follows, and lines in the font and size of the text beside them must hold a number. The head is read before the columns of the page and the foot after them. This does not apply to a page that is laid out by the regions of the layout model, which name the head and the foot themselves. The remaining words are divided by vertical bands of white space. Each band is classified. If the text on both sides reads as prose, the band separates columns. If the lines on both sides align row for row, the region is a table. Lines that align by chance do not make a table: when entries on one side begin beside the wrapped lines of entries on the other, the band separates columns. Otherwise the band is ignored. A picture beside text separates columns when the band is wide or at least eight lines on each side keep to it. Text on both sides of a picture is never one line: when at least two lines are divided by the same picture and nothing crosses its middle, the text left and right of it is read as two columns, however narrow the white beside the picture is. The columns continue above and below the picture as far as the lines on both sides keep clear of its width. A column of bullets beside its text, and a list of titles beside page numbers, are not tables. A narrow column of at least three consecutive list numbers belongs to the text beside it when every other column of the region has at least twice as many lines. Text set in widely different sizes within one column is not a table. When one side holds short worded labels that open beside the paragraphs of the other, as the side headings of a contract do, each label is placed before the paragraph it names. A label that ends with a colon, or that names one short entry, is written on the line of its value. The colon may stand at the start of the value instead. A label centred beside several lines is placed before the first of them. A picture among the paragraphs does not prevent this when there are at least four labels.
9. **Blocks.** Within a column, lines are grouped into blocks by spacing, indentation, type size and weight, and list markers. A line that holds words of the file beside words that OCR read from a picture has the type size of the words of the file. A number in brackets before the rest of a telephone number, as in `(617) 983-6800`, is not a list marker. Neither is a number before a small letter, as in `1. oktoobrist` or `(24) hours`, or a single small letter with a full stop, as in `v. Smith`, when the line above is full and breaks off inside a sentence. The number that follows the one at the head of the block opens a new item even there. The usual step between lines is measured for each type size of the column on its own, from lines of at least eight characters, so that neither closely set notes nor the limits of a formula make the lines of the text look like paragraphs. That step is held to 1.05 times the usual one of the document, because a column of one-line entries shows only the distance of its entries. It is not held where at least a third of the lines, and at least two, go on with a small letter and a word that had no place on the line before. A sentence that goes on from a full line in the same type, with a small letter, keeps its paragraph although the line below is inset or centred, although the type size changes within the lines, and up to 1.5 times the usual step. A change between bold and regular type at such a line end does not part it either, unless the first word is an address such as `www.example.org`. A line that ends well before the edge of its column, where the first word of the next line would have fitted, ends there on purpose when most lines of the group do the same, as in an address, a verse or the head of a letter; the next line then begins a block of its own. A single line in running text ends its paragraph when the first word of the next line would have fitted with three times the type size to spare. The room is measured up to the longest line of the paragraph so far, or up to the end of that next line. For a centred line it is what the longest line of the column with the same axis has more. Where the line ends a sentence, a new paragraph follows; elsewhere the line break is kept. This does not apply to a next line that begins with a small letter, or to large type. A block is first taken for a heading when it is larger or heavier than body text, or numbered as a section, and is short. A bold question may be longer. On a page where the decision trees apply, they then decide which blocks are headings. The line directly above a list of contents is a heading, and so is a line such as "CHAPTER 7" or "PART I" directly above a heading. A number that stands alone above a heading is joined to it. A list of names with reference marks, a line that consists mainly of a long number, and consecutive lines of the form "label: value" are not headings. A block opening with a list marker is a list item. Besides bullets and Latin letters and numbers, a marker can be a number of up to three digits in another script (`๑.`, `（２）`), a letter of another alphabet before a closing bracket (`β)`) or an encircled number (`③`). Small type low on the page that opens with a reference mark is a footnote. A monospaced block is code, unless it holds digits alone or its font sets a language. It does when at least half of its words have letters outside the basic Latin alphabet, or when some have and none contains a sign of code, such as `=`, `{` or `_`. A picture beside the text, the edge of a region or a row of dots can part a paragraph between two of its lines. Two blocks that follow each other in reading order, with at most pictures without words between them, are one paragraph again when the lower one begins at the same edge and at the usual step of the lines of both (within 6 percent), in the same type, with a small letter, and with a word that had no place at the end of the last line above. That line must have at least 20 characters. Pages laid out by the page model are left as the model divided them.
10. **Line ends and hyphens.** Lines are joined with a space. No space is inserted between two characters of scripts that are written without spaces, such as Chinese, Japanese and Thai. Within a line, Chinese, Japanese and Korean characters that are spread by less than 0.6 of the type size are joined into one word. No space is inserted inside a linked address that the file's link target shows to be one word. When the next line begins with a letter or digit, no space is inserted after a slash or a dash that ends a line directly after a letter or digit, nor after a hyphen that follows a digit. This does not apply to scripts written from right to left. A minus sign at the end of a line counts as a hyphen when two small letters stand before it. For a word that ends a line with a hyphen, the cases are taken in this order. A soft hyphen is removed. The hyphen is kept when the next line begins with a capital or with a character that is not a letter. It is kept in an address of the web or of electronic mail. It is removed when the joined form occurs elsewhere in the document. It is kept when the hyphenated form occurs elsewhere in the document. In a document whose distinct words are for at least one half in the English spelling lists or regular forms of their entries, it is removed when the joined form is such a word, and kept when both parts are such words of at least three letters each, or four where the first part begins with a capital. It is also kept where no program that divides words could have set it: after a capital that small letters follow (`PCR-based`), after a single letter (`e-mail`), where the first part ends with the first four or more letters of the second (Indonesian `masing-masing`), and in English before a listed word, if the first part already has a hyphen (`state-of-the-art`) or is a prefix such as `non` or `co`. Otherwise it is kept only if the document does not divide words at line ends. A document divides words when it has at least 20 lines and one line in 50 ends with a hyphen, unless these hyphens belong to compounds as far as the file tells: none of the parted words occurs in one piece, and at least half of them occur with their hyphen or begin like another word with a hyphen, as `mill-` and `l-` do in Maltese. In a sample of 1,637 files, 5,500 divided words of English documents had their answer elsewhere in the same document: the joined form was in the lists for 3,652 of them, of which 3,650 were single words. No space is written between a word and a closing comma, semicolon, full stop or parenthesis that is set apart only because its type differs, as after a raised number.
11. **Page furniture.** Text in the top or bottom margin that recurs across pages is a header or footer. A number that advances with the page is a page number. Turned text beside the body, such as a tab or a stamp, is a header. Line numbers in the margin, as on pleadings and transcripts, are taken out of the text and recorded as one furniture element with a number on each line. They must stand at an even pitch beside the text and count by one, with at least 15 numbers, or by five, with at least five. Numbers inside a region that the layout model reads as a table are left in the table.
12. **Bookmarks.** PDFium bookmarks are walked in pre-order through child and sibling links so nested depths beyond level 2 are preserved (up to 16). A block whose text matches a bookmark on its page (full text or stripped of a leading division prefix) is a heading at the bookmark's level, with each block claimed at most once. Where a document has at least eight such headings and its bookmarks have more than one level, a line that typography alone made a heading is returned to a paragraph if it is of body size, smaller than every bookmarked heading, not numbered as a section, and named by no bookmark.
13. **Heading hierarchy, extents and cross-references.** Split multi-line display headings (such as a bare `Part` or numeral prefix followed by its wrapped title line, or a numbered heading wrapped across two lines in the same face) are joined while keeping every native word and character accounted for. In a document of two or more pages, a heading on page 1 or 2 in the largest heading size, at least 1.5 times body size and used at most twice, is the title; a one-page document has no title element. In a document in which at least three headings match a bookmark, an ordered-tree pass assigns each heading a parent along the open right spine of ancestors using: declared bookmarks; exact dotted and alpha-decimal prefixes (`1.2.3`, `A.1`); macro-division ordering (`Book > Part > Chapter > Article > Section`) and attachment scope boundaries (`Appendix`, `Exhibit`, `Schedule`, `Annex`); document-learned counter nesting (`A. -> 1. -> a. -> (b)`); column-relative indentation across 1 to 4 columns; printed table-of-contents link witnesses; running-header echoes; and typography (clustering sizes within 4 percent native or 14 percent OCR, and treating four or more uppercase letters as all-caps). Non-recurring cover-page display lines before body prose do not swallow later sections. In every other document the headings get their levels from their style, and the tree follows these levels, with a `confidence` of 0.7. The first estimate assigns the same level to headings with the same style. The styles are ranked by type size, then by a division word such as "Part" or "Item" in the order in which these words first appear, then by the kind of number in the order of first appearance, the depth of a decimal number, capitals, bold type, italic type and underlining. Sizes within 4 percent of each other count as one, or within 14 percent for text read by OCR. Each style takes the level below the style ranked above it, to a limit of 6. A style that holds bookmarked headings takes their level. In a document of four or more pages a style used once does not lower the styles ranked below it. The choice rests on a measurement: on 54 web files whose bookmarks were removed for the measurement, the ordered-tree pass found the right parent for 70 percent of the headings and these levels for 69 percent; the pass was better on 8 files and worse on 11. Each heading receives an uncapped tree `depth`, `parent_order`, `ancestor_orders`, governed passage extent (`start_order..=end_order`, `start_page..=end_page`), primary decision `source`, `confidence`, and `alternatives` when competing parents score within margin; `Element.level` records the calibrated depth clamped to 1–6 for Markdown. Cross-references to sections, attachments, figures, tables, footnotes/endnotes and printed folios are resolved against the reconstructed tree and printed page-number map, reporting `resolved`, `ambiguous` (preserving conflicting candidates) or `missing`.
14. **Continuation.** A paragraph or list item of at least 40 characters that ends without closing punctuation at the foot of a column or page is marked as continuing in the next paragraph, when the two are of the same type size and either the second begins with a lower-case letter or the first ends with a comma or a hyphen. A table whose columns match the table that opens the next page is marked as continuing.
15. **Lists of contents.** This step runs before the pictures and tables of a page are sought. An entry is a title and a page: an Arabic number of up to four digits, a Roman number, or a page counted by chapter such as `2-14`. The page stands behind four or more dots, or behind a gap of 1.5 type sizes. A number with more numbers or dashes behind it on the same line is a figure of a table and no page. A list has at least four entries. If at least three fifths of them have dots, the pages must not decrease in three quarters of the steps from one entry to the next. A list without dots must stand under a heading such as "Contents" (36 names in 18 languages) or in a region that the layout model names a list of contents, its pages must rise in nine tenths of the steps, and four fifths of them must end at the same edge. A title that runs over several lines becomes one entry. A menu with prices or a form with dotted blanks does not meet these conditions. The level of an entry follows the parts of its number, such as `2.1.3`, or how far it is set in. In a file with fewer than four bookmarks a block that repeats the title of an entry on the page of that entry is then a heading (step 12). Its level comes from its type, because levels taken from the list agreed less often with the bookmarks of files that have both. The printed number of a page and its place in the file differ by a fixed amount, which the titles found on their own pages give; at least three must agree on it.

#### Tables declared by the author

A tagged PDF states which words belong to which cell and row of a table. Office programs write such tags by default. The parser takes a table from the tags before it looks for ruled lines or white gaps, if the page confirms it. The element in the JSON then has the evidence `declared`.

1. **Rows and cells.** The rows are those of the tree. The column of a cell follows from the order of the cells and from the stated spans.
2. **Unstated spans.** Microsoft Office states no spans. A cell that another cell covers is missing from its row, and Excel also leaves out empty cells. If the rows of a table without stated spans have different numbers of cells, the rows with the most cells show the columns. The cells of every other row are laid over these columns in their order, so that they stick out of their columns, miss their alignment and leave columns out as little as possible. A cell whose words are centered on several rows that leave its column out covers these rows.
3. **Several records in one row.** If all cells of a row have the same number of lines, three or more, at the same heights, and one of the cells lists figures, each line becomes a row.
4. **Signs in columns of their own.** A column that holds only opening brackets or currency signs is joined to the column on its right. A column that holds only closing brackets, percent signs or note marks is joined to the column on its left. Dotted leaders do not count toward the width of a cell.
5. **Titles and notes.** Leading and trailing rows that consist of one cell across all columns are taken out of the table and read as text, unless a ruled line encloses them or a similar row farther down heads another section.
6. **Check against the page.** The columns must follow each other from left to right and the rows from top to bottom, and at most one cell side in 50 may reach into a neighboring row or column. Otherwise the table is not taken.
7. **Tables that arrange the page.** A table is not taken if it contains another table, if one of its cells holds several rows of the same three or more columns, if more than half of its words run across all columns, or if at least 20 words, and one for every five of its own, stand between its cells without being part of it. A table of two columns whose first column holds only list numbers or bullets is read as a list.
8. **Tables in pieces.** Excel can write one table as many small ones, down to one for each cell. A table is a piece if it has a single row or column with text, if other words stand beside at least half of its rows and at the same heights, or if two other tagged tables touch it on one side. Three or more pieces that stand side by side, or at most three type sizes below each other, are put together: cells at the same height form a row, and the columns follow as in rule 2. A cell in larger type that stands alone in its row starts a new table. A small table above, below or among the rows joins if the columns stay the same. The result is taken only if it is complete by the same tests and passes rule 6. Otherwise the page is read by its lines and gaps.
9. **Header rows and continuation.** A row of labels directly above a table without a header is taken in if each label stands over a column of its own. A second table directly below with the same columns and no header continues the first.

A table found by white gaps on such a page is dropped if the author marked at least nine tenths of its words as one paragraph. Justified text can look like columns.

Headings, lists, reading order and descriptions of pictures are not taken from the tags.

#### Checks against neighboring blocks

The parser can retain a weak table label on the same line as a strong candidate. Weak numeric cells and rows without a strong candidate need matching left edges, centers or right edges on two nearby lines. Bands on the same baseline have zero intervening lines. For an uncaptioned grid of horizontal rules the parser checks for text crossing a narrow strip and for a competing table with aligned columns before assigning words to the grid.

A separate row of year labels inside a statement can start a second table. The labels must repeat the start of the first header. The parser checks both layouts, their column counts and their word coverage before splitting. A centered label in the left column can span several rows beside grouped column headings. For an inferred header, the parser checks for a row of amounts and for up to two lines of labels followed by two numeric records. A cell spanning the proposed boundary prevents the adjustment.

Spacing, type size, indentation and a following list restart can identify a heading between blocks. On a single page, a smaller first subsection can identify a numbered section title in the top margin. A sequence of matching section numbers can place a subsection below its parent even if it uses larger type. A level taken from a bookmark is retained.

#### Charts

In most PDF files a chart is a drawing made of rectangles, lines and curves, and its data can be calculated from their positions. The crate `crates/librarian-charts` does this. It performs no file access and uses no model. The parser gives it the words of a page and its visible shapes with their colours, before tables and paragraphs are looked for. It is always on. A page whose text nearly all runs upwards or downwards is turned first. A page with more than 60,000 shapes or 400,000 points is read without it, and so are the pages of a Studio project.

1. **Axes.** A row or column of printed numbers is an axis when the numbers are a straight-line function of their positions, or their logarithms are. Percent signs, currency signs, scale suffixes, grouped digits, decimal commas, bracketed negatives and powers of ten with a raised exponent are read. Grid lines and tick marks give the exact positions when there are any. A second axis can stand on the other side.
2. **Marks.** Bars that stand on one base form a set: side by side, stacked, or stacked to a whole. Lines may be drawn as one path, in pieces, or as the outline of their stroke. Areas must stand on the base or on another area. Pie and ring segments are measured by their angles, also where the circle is stretched or drawn tilted. A bar that a later one covers is left out, and where the parts of a stack overlap in the file, each counts as far as it can be seen. Bars and segments with a gradient take their colour from a small picture of the page. Single markers and lines across the chart are read as well.
3. **Names.** Categories are taken from the labels along the other axis, in one or two levels, straight or turned. Where only some labels of a regular sequence are printed, such as every fifth year or every third month, the others are filled in. Steps finer than the printed ones, such as the quarters between printed years, are used only where the points of the lines or the bars lie on them. Otherwise only the printed steps are written, because a value between two points would be invented. Month names are known in 14 languages. Series are named by the legend, matched by colour, form and dash, or by a label at the mark or at the end of the line. A legend entry can show two colours of one series side by side.
4. **Printed values.** A number printed at a mark is written as printed. It confirms the axis only where it agrees with the length or height of the mark. Where most bars agree with their numbers, a number in the usual place of another bar is its value even if the bar has a different length, because charts drawn by hand are not always true to scale. Where most numbers contradict the axis, only the values that agree with their numbers are written, and the rest is left empty. Numbers at both ends of a line correct an axis whose labels stand a little off. Without a numeric axis, bars and lines are read when the numbers printed at them agree with one common scale.
5. **Measured values.** A mark without a printed number is measured on the axis and written with as many digits as a tenth of a point on the page can support. In the Markdown such a value has `~` before it, and the line "~ measured from the drawing" stands under the table. An axis without grid lines or tick marks is known only from the middle of its labels, which can shift all values of a chart by the same small amount. The mark says how a value was obtained, not how wrong it may be. On the development pages with printed numbers 10.7 percent of 460 such values are off by more than 2 percent and the rounding, 4.1 percent by more than 5 percent and 0.7 percent by more than 20 percent; section 7.19 has the details. Check such a value against the page before a decision depends on it.
6. **Zero and missing.** A zero is written as 0 when the drawing shows it: a bar of no height, a stroke in the colour and width of a bar on the line where the bars begin, or a printed zero in that place. A printed zero alone is accepted when most bars carry their numbers, or when the axis is known, begins at the foot of the bars, and no other number stands in the same row or at the same place. In every other case the cell is empty and the entry in the JSON is null. An empty cell can be a missing value or a zero of which the file holds no trace: Chrome leaves a bar of no height out of a PDF that it prints.
7. **Acceptance.** Points for the number of labels, marks, names and agreeing values, and against marks without explanation, decide whether the drawing is a chart. A drawing that does not reach the limit is left to the following steps as before.

Tables that are certain without the chart come first: a table that the author tagged, and a drawn grid with text in most of its cells. Where a chart has taken a word of such a table, the charts of the page are read again without the words and lines of that table, until none of them does. A drawn grid gives way to a chart that is well proved by its axis or its numbers, because a chart with grid lines can look like a grid.

The words of an accepted chart belong to its element, and its title is a caption before it. An error of the source, such as a label printed at the wrong bar, is not corrected.

### 4.3 Page structure models

`parse --structure` adds two models that run on the processor of the computer. They see an image of the page and return positions. They supply no text.

| Model | Returns |
| --- | --- |
| PP-DocLayoutV4 page layout model | Regions of the page with a kind, a score and a place in the reading order: title, section header, text, table, contents, picture, chart, seal, caption, footnote, formula, formula number, code, reference, side text, page header, page footer and page number. The page is scaled to 800 by 800 pixels for the model. The convolutions of the model are computed in 8 bits. Regions scoring below 0.3 are dropped, and of two regions that cover the same place the one with the higher score is kept. The other is noted with it as a second reading if it scores at least 0.02 |
| TableFormer | For the image of one table, the grid of rows and columns, the merged cells, the header cells and a box for each cell |

The page is first reconstructed without the models (section 4.2). `routed` then selects the pages on which it found a table or an image; `all` selects every page. A selected page is rendered, read by the models and reconstructed again with the regions as evidence. A page whose text runs sideways or upside down is turned upright for the models, and the regions are turned back to the page as displayed.

1. **Table boxes.** The box of a table grows to hold the words it cuts. It takes in lines directly above that carry column names and lines directly below that carry further values. A table of figures that the first reconstruction found and the layout model did not mark is also read by the table model.
2. **Drawn grids and the table model.** A drawn grid is kept unless the table model describes the same place better: the grid leaves out words that the model's table holds, holds many words outside it, has no vertical lines, or packs several values into a cell. A table recognized only from white space is replaced by the model's table, or dropped where the models see no table, unless it consists mainly of figures. A drawn grid that covers a large part of two or more table regions is not used. Numbers in its first column alone do not count, and a place that the layout model reads as list items is not a table. A table region is ignored when more certain text regions fill the same place, as in a list of references. A table that section 4.2 found gives its words back when the layout model marked no table there and most of its words lie in a picture, such as the grid of a chart, or in regions of text. In the second case a table that consists mainly of figures stays. A table that the author declared in the structure tags always stays.
3. **Cells.** Words are placed in the cells by position. The boundaries of the model's columns move to the nearest white space and those of its rows to the nearest drawn line. A currency sign stays with its number. A row that holds several values one above the other, and a column that holds two separate columns of values, are divided. A column of text with occasional numbers standing apart in front of it is divided as well. Rows of amounts are not header rows.
4. **Long and adjacent tables.** Tables printed side by side under the same column names are read one by one when a clear band that no line crosses divides them, and either each has its own title or the lines under their headings stop at the band. Otherwise they are taken for one table that continues in a second half. A table of more than 40 lines is first read whole. If the model reports more than 32 rows, or reaches its limit of cells, the table is read in slices of up to 28 lines, cut at the widest gaps between lines. The slices are joined by the positions of their columns. A column that is blank in one slice keeps its place.
5. **Text.** The model often marks a block and also single lines or parts of it. The parts are used if there are at least two of them, they fill at least half of the block and their scores are on average at least half of its score; otherwise the block is used. A region of running text that covers at least 60 percent of the page is not used, and its words are laid out by section 4.2. Every word that is not in a table goes to the smallest region around its center. Words of a line that the edge of a region cuts off go with the rest of the line. The box of a region of text is then the box of its words with a small margin: half a point on a page of letter size. A region of text is one block, except where the type of the file sets a line apart. The boundaries are a line that the author broke on purpose and, outside a region of a title or section header, a change between bold and regular type. Each part is judged as a heading by itself (point 6). Parts that are no headings are joined again, and the boundary between them becomes a line break. The type of a scan sets nothing apart. A region that holds several list items, consists mainly of a listing or is a table of contents is divided as section 4.2 divides it. The number beside a formula is joined to the formula. The kind of the region gives the role: heading, caption, footnote, page header, page footer or page number. Side text is a page header only within the outer tenth of the page. Elsewhere a single line of side text that starts with a number, such as the clause title in the margin of a contract, is a heading. Words over a picture stay with the picture. A chart that was read from the drawing takes the place of the picture that the model sees there. Words that no region holds are laid out by section 4.2.
6. **Headings.** Whether a region of text is a heading follows from two estimates: the score that the layout model gives a title against its score for any other kind, and the estimate of the decision tree of section 4.2 from the type size, the weight and the spacing. The two are multiplied as odds. A block that starts with a label such as "Figure 3" is a caption unless the model took it for the title of the document. A caption without a label that stands above its picture or table is judged by its type alone. A block that consists mainly of figures is a heading only on strong evidence. That the model took a place for side text does not count against a heading. A page header is judged in the same way if the model's score for a title is more than a fifth of its score for a page header and the same text heads no other page of the document.
7. **Reading order.** The regions follow the order that the layout model gives them, except that parts which stand one above the other in the same column are read from top to bottom, and side text is read directly before the text beside it. Words that no region holds follow the region above them in the same column, or come before the region below them if there is none above.

The structure decoder of TableFormer runs in Rust and predicts several cells at a time from the rows already read; the predictions are checked and the result is the same as reading cell by cell. A table with a slice for which the model reaches its limit of cells without an end is left to section 4.2.

**Careful reading of tables.** `parse --structure=careful` runs the same structure pass as `all`. It then shows the tables to the vision model of section 4.1. The model writes out what it sees, with each table as rows and cells. Only the arrangement is taken from it. The words are those of the file, or of the local OCR on a scanned page.

1. **What the model sees.** For each table that the models of this section or the rules of section 4.2 found, a strip of the full width of the page is cut, from 36 points above the table to 24 points below it. Strips that touch are joined. The page is drawn with 2048 pixels on its longer side. A strip with more than 700 words is not read, because the answer would exceed the limit of the model.
2. **Matching.** The words of the answer are matched with the words on the page. Sequences that occur once on both sides are matched first. They give the position of the rows and columns, by which repeated words are then assigned. A word on the page that the answer lacks goes to the cell at its position. A word of the answer that the page lacks is not used. Of two answers for the same words the first is used.
3. **Numbers.** The printed position decides where a number stands. A number is taken out of the cell that the answer gives it, and goes to the cell at its position, in three cases: two numbers of a row are printed in the opposite order to the rest of the table; a number is printed above one that belongs to an earlier row of its column; or a cell holds two numbers with a gap between them, and one of them stands under the numbers of the next column, whose cell in this row is empty. A table that runs from right to left is recognized by its order.
4. **Printed lines.** Cells whose words stand on one printed line are put in one row, and a header is put in the row on which it is printed, unless ruled lines enclose it over several rows. A header that the model put beside its columns is moved over them. A label that ends before the next column begins is not merged with that column. Values that the model put under an empty column, although they are printed below the header of the neighboring column, are moved to that column. A merged cell that would reach into another cell is reduced to one free place.
5. **Conditions.** The table is used if at least 90 percent of the letters in its area are matched, at least 60 percent of the words of the answer are found on the page, and at most 3 percent of the filled cells lie outside their column or gave up a number in step 3. If the area that the model states does not meet these conditions, the whole strip is tried. An answer that consists of one complete HTML table without a position is looked for in the whole strip. Of an answer that the model did not finish, only the finished tables are used. A table of more than 40,000 places is not used.
6. **Replacement.** The new table replaces an earlier table if it, or other text in the answer, holds at least 90 percent of the words of the earlier one, and if no printed line with two or more numbers is missing. Otherwise the earlier table stays, and no new table that overlaps it is used. A merged cell of the earlier table is kept if the cells that it covers in the new one are empty. The rows beside a header that is merged over several rows are header rows.
7. **Review.** Each page with a table receives at least the review tier, because a second reading of the same page is not a proof. The reason states whether the reading matched the earlier table, replaced it, or was not used. The earlier and the new tables are compared by their size, cells, spans, header flags, words and text. The list of regions is empty, which requests a review of the whole page. Higher tiers and existing reasons remain. A table that neither reading finds is not reported.

A drawn grid gives way to a table from this reading that covers more than half of it. The accounting of section 6 applies as before.

### 4.4 Other formats

The parser reads these files with its own code. It starts no other program and contacts no service, and it does not fetch pictures, style sheets or other parts that a file refers to by address.

**Pages.** A PowerPoint slide, a sheet of a workbook and a part of an EPUB book each count as one page. In Word files a page begins where the file records a page break or where Word last placed one. The other formats have one page. Widths, heights and positions are 0, because these files do not state them.

**Structure.** Headings, lists with the numbers a reader would see, tables with merged cells, footnotes and endnotes, headers and footers, captions, links and inline styles are taken from the file. In Word and OpenDocument files the numbers of lists and headings are computed from the numbering definitions. On slides the text is placed in reading order by position, and speaker notes follow under the heading "Notes". The cells of a workbook are written as the program would show them, with their number and date formats. A formula without a stored result is shown as the formula. Regions of a sheet separated by empty rows or columns become separate tables. A mail message gives its subject as the title, then its sender, recipients and date, and its body. Attachments are named, and with the attachments option of section 3.1 they are saved and read. A ZIP archive or a mailbox gives the list of its files or messages.

**Headings without a heading style.** Many authors mark a heading by hand, with bold type or a larger size, and leave the paragraph style unchanged. In Word, RTF and OpenDocument text files a paragraph outside a table is read as a heading when all of the following hold:

- It stands out from the text of the file: it is bold throughout, at least 1.15 times the size in which most of the text is set, underlined throughout and at most 10 words long, in capitals, enclosed in the brackets 【】, or centred and the first paragraph of the file. A look that more than 35 percent of the text shares does not stand out, except in capitals and in the first paragraph, and capitals do not when more than 40 percent of the text is in capitals.
- It is at most 18 words and 140 characters long, is not aligned to the right, does not end like a sentence unless it is numbered, and is not a bullet, a figure or table label, a line to be filled in, an address or telephone number, or a field with its value such as "Date: 5 May". A numbered prefix such as "Step 2:" is allowed.
- Text, a list or a table follows it. A line that ends with a colon must be followed directly by its text.
- It is not one of three or more consecutive paragraphs of the same look, as in an address or a signature block, unless it is numbered.

If more than three fifths of the paragraphs qualify, none is taken. The levels follow step 13 of section 4.2, and a level given by a style of the file is kept. These headings have the evidence `layout`; everything the file states itself has `declared`.

**Formulas, charts and diagrams.** Word and OpenDocument formulas are written in LaTeX between `$` signs. The values of a chart are written as a table under its title, except in a workbook that already shows them in a sheet. The texts of a diagram are written as a list.

**Tracked changes and comments.** Tracked insertions are kept, and tracked deletions and comments are left out. In Word and RTF files the redlines option shows all three. Inserted and deleted text receive the span member `change`. Text that one author inserted and another deleted counts as deleted. A move is a deletion at the old place and an insertion at the new one. Paragraphs joined by a tracked deletion stay apart, and deleted table rows are shown. A change of formatting is not shown. Each comment becomes a footnote with the label `c` and a number, in the order in which the commented passages end. The note gives the author, the date, up to 200 characters of the passage and the comment. The passage is quoted without its deletions, unless nothing else is left. The changes and comments of OpenDocument files and the comments of workbooks and presentations are only counted.

**What is left out.** Hidden text and hidden shapes are left out. Hidden sheets, rows, columns and slides are kept. Each of these, and the number of changes and comments not shown, is reported in the routing reasons of the page. Embedded documents are read only with the attachments option. Without it their number is reported on the first page.

**Blackened text.** In Word, RTF and OpenDocument text files, words whose colour is stated as black or nearly black on a black highlight or shading cannot be read on the page. They are written as `█████`, and their number is reported. Words with a black highlight and no stated colour are kept, because programs differ in how they show them. In Word and RTF files their number is reported too. Light words on a dark ground are ordinary text.

**Accounting.** The letters and digits of the text parts of the file are counted separately from the reading. The count must equal the number written. A difference is reported as a finding with the tier `review`.

**Damage.** When a part of a file cannot be read or is missing, for example one slide, one sheet, a header or a chart, the rest of the file is read and the part is named in a finding. A file whose main part cannot be read is refused.

**Tiers.** A page has the tier `review` when there is a finding, `vision` when it holds a picture without a description, and `deterministic` otherwise. Small icons keep explicit non-empty descriptions (such as HTML `alt` or `aria-label` on status icons in tables), while decorative marks (`alt=""`, `role="presentation"`, `role="none"`, `aria-hidden="true"`) and small icons without a description or with a file name for one are omitted. Non-small inline HTML images without a description are emitted as undescribed pictures and routed to `vision`.

**Limits.** One part of a file may hold at most 512 MiB after decompression. Those inside a list follow the list, so that they do not divide it. A description inside a line is separated from a word beside it by a space, except a description of one character, which can be the first letter of the word. Cells beyond row 1,048,576 or column 16,384 are left out and reported. A CSV file may hold at most 20,000,000 cells. HTML nested more than 4,000 levels deep is read without its structure, and this is reported.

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
| unchanged | Characters were corrected from the names inside a font (section 4.1) | "the text layer gives wrong characters for a font; they were restored from the glyph names of the font" |
| `review` | A font was read from the shapes of its letters (section 4.1) | "the text layer gives wrong characters for a font; they were restored from the shapes of its letters with a certainty of N percent" |
| `review` | The words of a font fit a language only with another code page (section 4.1) | "the text layer gives wrong characters for a font; its words fit a language when they are read with another code page" |
| `ocr` or `review` | Words use a font that does not spell words of a known language (section 4.1). The tier is `ocr` when they are more than half of the words of the page | "N word(s) use a font whose characters do not spell words of a known language; its character table may be wrong" |
| `vision` or `review` | Local OCR left out lines that it could not read. The tier is `vision` when there is one such line, or more, for every four words read | "N line(s) in images look like text, but local OCR could not read them" |
| `review` | Of the words read by local OCR, more than a quarter, and at least eight, have a score below 0.8 | "local OCR was unsure of N of N words; compare them with the page image" |
| `vision` | The page holds signs of musical notation (section 4.1) | "N sign(s) of musical notation are not in the text" |
| `review` | Local OCR read a single Chinese, Japanese or Korean character without certainty on a page in an alphabet (section 4.1) | "N single character(s) of another script were read with doubt and are not in the text" |
| `ocr` | A character of a restored font was not confirmed, or has several glyphs of the same extent and could not be decided | "some characters of a restored font could not be told apart" |
| `review` | Words lie under a box that is painted over them | "N word(s) lie under a box painted over them and were left out of the text; the file still contains them" |
| `review` | A hidden text is drawn once more as shapes, and no word was read there | "N hidden word(s) are drawn once more as shapes and were left in the text; compare them with the page" |
| `review` | Letters or digits are printed on different ones, and no box hides the first text | "N letter(s) are printed on other letters; a word or number there may be a mixture of two" |
| `review` | The PDF holds embedded or attached files that were not saved. Electronic invoice data, which are read, do not count. The first page carries the reason | "the file holds N other file(s), which are not read" |
| `review` | The pages and the invoice data of the file differ (section 3.6). The first page carries the reason | "the pages do not agree with the invoice data in FILE: ..." |
| `review` | The sums in an XML invoice do not come out (section 3.6) | "the sums of the invoice do not come out in FILE: ..." |
| `review` | A formula could not be put together with certainty and was left as words | "mathematical expression structure or symbol identity needs confirmation" |
| `review` | A digital signature does not hold (section 3.7). The first page carries the reason | "The signature of NAME does not hold: ..." |
| `review` | The text of the page changed after a signature (section 3.7) | "the text of this page was changed after the signature of NAME" |
| `review` | The look of the page changed after the last signature (section 3.7) | "something was added or changed on this page after the signature of NAME" |
| unchanged | The file holds an earlier state of the page with words that it no longer shows (section 3.8) | "the file still holds an earlier state of this page, with N word(s) that are no longer shown" |
| `review` | Table alignment or the rows inside a grid are uncertain | "table rows or cell structure need confirmation" |
| `review` | The program failed while it laid out the page (section 6) | "the layout program failed on this page; it was laid out from its words alone" |
| `review` | A word was lost or doubled in the first layout of the page (section 6) | "the word accounting failed with the lines and shading of this page; it was laid out from its words alone" |
| `review` | A sum in a table of the page does not come out (section 6.1). On a page of the tier `ocr` or `vision` the reason is added and the tier stays | "a sum in a table does not come out: check its amounts against the page" |
| `deterministic` | None of the above | "native text layer reconstructed deterministically", or "the page is blank" |

**Short pages.** A page with fewer than 16 letters and digits can be a scan, or it can be a slip sheet, a page number or a blank page. The command `parse` draws such a page at low resolution, unless an image region is already reported or the text holds no more letters and digits than other signs. It compares each pixel with its neighbors. Edges inside the boxes of the words, along ruled lines and along the borders of filled boxes at least 36 points long are explained. If fewer than 40 edge pixels remain, the text explains the page. Otherwise the area of the remaining marks is recorded as a region that has not been read, and with `--ocr` that region is read. A drawing that takes more than 30 seconds is stopped, and the page is then reported as having no usable text layer.

The first applicable text-layer reason is recorded. The parser adds image and table reasons with their affected regions. The page takes the highest tier among those recorded, in the order `ocr`, `vision`, `review`, `deterministic`.

## 6. Accounting

For a PDF, after reconstruction the parser verifies that every word of the file, and every word read by local OCR, belongs to exactly one element, and that the count of non-space characters in the elements, plus the hyphens removed at line ends, equals the count in the file. If either check fails, the pages concerned are laid out once more from their words alone, without lines, shading, tags, charts and model regions. They get the tier `review`, and `stats` lists them under `simplified_pages`. If the counts still differ, the parser writes nothing for that file and reports them. If the program itself fails on a page, that page is treated in the same way, and the rest of the file keeps its layout. A page that fails once more is written line by line, without columns and tables. The sweep of section 7.4 counts all these cases as failures. The parser's automated tests assert this check, and every measurement run of section 7 exercises it.

### 6.1 Sums in tables

A total that is the sum of the amounts above it proves these amounts, because a wrong digit in any of them would break the sum. In every table with six or more amounts the parser looks for such sums, in the columns and in the rows. It changes no amount.

1. **Amounts.** An amount is a number alone in a cell of one row and one column below the header, with or without a currency sign, brackets for a negative number, or a note mark. A dash counts as zero. Percentages, and rows that hold only years, are left out. If commas may be decimal signs, both readings are tried. The comma is taken for the decimal sign if this proves more amounts and leaves no more broken sums.
2. **Sums.** A total can be the sum of all amounts before it that no earlier total has taken, or of the last few of them. It can also be the first of the last few less the others. For three or four amounts any combination of signs is tried, except one in which two equal amounts cancel. Each line is read in both directions, so that a total can also stand first.
3. **Evidence.** The evidence for a sum is the logarithm of the chance that numbers of this length add up by accident, after the number of combinations tried and of the lines is taken off. The evidence for the same sum in several columns or rows is added. A sum counts from 5 bits, and one that holds in a single line from 9 bits.
4. **Broken sums.** If a sum holds in most of the columns or rows where its amounts stand and fails in one, that one is reported. Differences that rounding explains, blank cells, and amounts that come out with other signs are not reported. The report also requires one of two things: another digit in one of its amounts would make the sum come out, or the sum of a column and that of a row both fail and ask for the same value in the cell where they cross. The cause can be a digit that was read wrongly, a cell in the wrong place, or an error in print.
5. **Another reading.** `likely` names one amount and the value that makes the sums come out. It is the cell where a failing column and a failing row cross and ask for the same value. Without such a cell it is an amount for which one digit changed, missing or added, two neighbouring digits exchanged, or the separator moved is enough. If several amounts qualify, none is named.

On a page with a broken sum the route is at least `review`. `librarian parse` prints how many amounts of tables their sums prove, and the pages with a sum that does not come out.

Measured on 2026-12-28 with `tools/bench/sums.py`, on tables with six or more amounts that the parser read from the text layer:

| Tables | Amounts | Proved | Proved when every digit is drawn at random | Sums reported as broken |
| --- | --- | --- | --- | --- |
| 2,108 on pages of annual reports (FinTabNet) | 63,029 | 62.5 % | 0.09 % | 5, in 3 tables |
| 238 on other pages of annual reports (FinTabNet) | 7,024 | 53.5 % | 0.14 % | 2, in 1 table |
| 483 in 597 PDF files from the web | 16,795 | 25.2 % | 0.25 % | 2, in 1 table |

All three sets were looked at while the rule was made. In the five tables with a broken sum the printed amounts do not add up. In one of them the total reads 51,993 where its row and its column both give 51,933; in another a term reads 3,059 where two sums ask for 3,509.

In a second run one digit of one amount was changed, twice in each table. Of 2,452 amounts that a sum had proved in the first set, 3 still counted as proved after the change. The report named a broken sum for 1,325 of the 4,212 changed tables. It gave another reading for 417 of them, and that reading was the original amount in 416. An amount without a proof is not wrong; most tables of measurements, prices or shares hold no sum.

## 7. Measurements

See the [December 2026 parser comparison](PARSER_COMPARISON.md) for local timings, scores, coverage and known omissions.

Use the [archived comparison guide](../tools/bench/comparison/README.md) to run `dp_pair.py` against published Nutrient Markdown or `trial_parsebench.py` against Nutrient DWS Agentic on three ParseBench v1 tasks. Stage the public inputs separately. Only aggregate holdout results are for reporting.

The first measurements below date from 2026-11-10. Subsequent runs are dated separately. Keep test documents and third-party outputs outside the repository.

Use a Python 3.12 or later virtual environment with `tools/bench/requirements.txt`. Install the dependencies in that environment. The isolated scorer skips user site packages. The three drivers accept `--pdfium FILE` to select a library. Otherwise Librarian uses its normal engine lookup. `tagged.py` also needs Poppler's `pdfinfo` on PATH. `sweep.py` accepts `--jobs` (default 4), `--timeout` in seconds (default 60), and `--ocr` with a value for the option of `librarian parse`. Without `--ocr` it reads scans if a local engine is installed.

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

This comparison uses Poppler's structure tree. The parser itself reads only the tables of the tree, as section 4.2 describes. `tagged.py` stores the extracted references in `truth/` and the predictions in `md/`. `python3 tools/bench/tags2md.py INPUT.pdf NEW.md` extracts a single reference. A failed Poppler invocation or a tree with no usable blocks stops the comparison. A PDF can declare itself tagged while returning an empty tree.

```sh
python3 tools/bench/tagged.py --librarian target/release/librarian \
  --pdfs /path/to/tagged-pdfs --out /path/to/tagged-results
```

`tools/bench/tag_blocks.py` compares the reading order and the headings of many pages with their tags without parsing the PDFs again. Its input is one line of JSON for each document, with a `name` and an `input` that holds `format`, `pages`, `fonts` and `outline` as a layout file written with `--words` does, and the structure tags of each page. The example `page_blocks` hides the tags from the parser and writes the blocks that it finds. The script reports how many of the author's blocks stay in one piece, how many successive blocks keep their order, how many headings are found and how many other blocks are called headings. One tenth of the documents, chosen by their names, is left out; `TEST=1` counts only that tenth. The pages are read without the layout model.

```sh
cargo run --release -p librarian-core --example page_blocks < pages.jsonl > blocks.jsonl
python3 tools/bench/tag_blocks.py blocks.jsonl pages.jsonl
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
| A phrase in bold or italics that ran over a line end was divided into two paragraphs, and so was a name whose initial began a line | When the first word of a line did not fit on the line before and the sentence goes on, the line belongs to that paragraph |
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

Bold and italic on scans were measured on 28 December 2026 on two sets of page images. One holds 123 pages of real PDF files whose fonts are known, with 38,031 words: 92 percent of the bold words were found, and 94 percent of the words reported as bold were bold. For italic the figures are 91 and 95 percent. The other holds 100 made pages with 27,150 words in 15 typefaces that the fit never saw, turned, blurred, thinned, thickened or speckled as scanners and copiers do: 94 and 96 percent for bold, 81 and 94 percent for italic. The decision trees were fitted to 599 made pages in 82 openly licensed typefaces, whose text comes from the documents of this repository. The scripts and the list of pages are in `tools/train/faces/`.

The sweep of section 7.4 was repeated on 1,694 files with 4,558 pages, without models. It parsed 1,637 and refused 57: 34 are password-protected and 23 are damaged or not PDFs. No process crashed and no accounting check failed. The parse time was 4.8 ms per page.

A second sweep of 480 of these files used `--ocr --structure=routed` in long-lived processes. It parsed 471 files with 1,721 pages, of which local OCR read 180 and the models 308, and refused 8. One file ended the process: PDFium aborts when it draws the malformed JPEG 2000 image of `jpx_numcomps.pdf` from the pdf.js collection. That file parses without `--ocr`.

The parser now reads files in worker processes. On the same computer the 200 pages of the collection took 0.6 seconds without OCR and 19.8 seconds with it. The sweep collection of 1,699 files took 6.4 seconds without OCR: 1,637 files with 4,558 pages were parsed and 62 refused, of which 34 are password-protected, 23 damaged or not PDFs, and 5 links to missing files. With `--ocr` it took 455 seconds, with the same files parsed and refused. `jpx_numcomps.pdf` ended its worker twice and was then read without OCR, with a note. No other file was affected.

### 7.12 Decision trees, 2026-12-26

These figures are for `parse` without OCR and without `--structure`. The collection, split and scorer of the first table are those of section 7.1.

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

`--half` takes `dev`, `hold` or `all`. `--group` takes `table`, `text_content` or `text_formatting` and can be repeated; without it all three are scored. `--ocr`, `--structure`, `--library` and `--llama-server` are passed to the parser.

`tools/bench/frontier.py` parses and scores any part of ParseBench and of its second collection, ParseBench 2, with the same division. It keeps the scores of each page by the content of its output, in `--cache` or in `scorecache` beside `--out`, and scores only the pages whose output changed. Options after `--` go to `parse`.

```sh
python tools/bench/frontier.py --librarian target/release/librarian \
  --data /path/to/ParseBench --data2 /path/to/ParseBench-2 \
  --half dev --part table --part forms --out /path/to/new-folder -- --ocr --structure=all
```

`--part` can be repeated; without it all parts are scored. The parts are `table`, `chart`, `text_content`, `text_formatting` and `layout` of the first collection, and `text`, `headings`, `strikeout`, `underline`, `tables`, `complex_table_headers`, `financial_tables`, `insurance_filing_tables`, `dense_tables`, `charts`, `layout2`, `forms` and `fillable_forms` of the second. `--library` names the workspace whose engines are used, `--workers` the number of scoring processes. `--parsed DIR` scores the output of an earlier run without parsing. `tools/bench/rivals.py` scores outputs that other engines have published for the development half, and `tools/bench/oracle.py` computes the score of a router that always picks the best engine for a page.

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

### 7.15 Careful reading of scans, 2026-12-27

The text part of [ParseBench](https://huggingface.co/datasets/llamaindex/ParseBench) has 506 pages, divided as in section 7.12 into two halves of 253. The text score is its content faithfulness, the mean of text correctness and reading order. The formatting score is its semantic formatting. Both runs used `--structure=all`. Of the held-out half only totals were read. The figures of this section were measured before the rule for omitted words in step 5 of section 4.1 was widened to words with a digit or more than one letter. They have not been measured again since.

| Text | Development | Held out | All |
| --- | --- | --- | --- |
| Librarian `--ocr` | 0.855 | 0.842 | 0.849 |
| Librarian `--ocr=careful` | 0.874 | 0.854 | 0.864 |
| Nutrient, published | | | 0.845 |

| Formatting | Development | Held out | All |
| --- | --- | --- | --- |
| Librarian `--ocr` | 0.725 | 0.716 | 0.721 |
| Librarian `--ocr=careful` | 0.743 | 0.725 | 0.734 |
| Nutrient, published | | | 0.647 |

Most pages hold no doubtful line and do not change. Of the held-out pages 48 gained more than 0.005 in the text score and 4 lost more than that. The largest gain was 0.422 and the largest loss 0.048.

The second test uses pages whose text is known. They are images made from PDF files and then blurred, darkened, thinned or given noise, as in section 7.11. Of 320 images, 98 were hard to read: the recognizers alone found between 40 and 93 percent of their words. 36 of the 98 were drawn by lot. The words were compared without regard to their order.

| Words | Right, of 14,769 | Misread | Unlike any missing word |
| --- | --- | --- | --- |
| Recognizers only | 12,366 | 1,186 | 735 |
| With careful reading | 12,886 | 812 | 593 |

1,278 words were taken from the careful reading, and 82 percent of them are right. 1,012 of them have a confidence of at least 0.9, and 91 percent of these are right. Of the 266 with a lower confidence 50 percent are right.

The limit of -4 for the evidence was chosen on these pages and on the development half. Without a limit 12,884 words were right. The limit is therefore no loss here, and it keeps out words that the image contradicts. It costs 0.001 on the development half.

The 36 pages took 52 minutes on four processor cores without a graphics processor, during part of which other programs ran. Without careful reading they take 32 seconds on the idle computer.

`tools/bench/parsebench.py --group text_content --group text_formatting --structure all --ocr careful --llama-server /path/to/llama-server` repeats the first measurement.

### 7.16 Scans read by default, and tables from tags, 2026-12-27

ParseBench, development half, on Linux with four processor cores. The first column is `parse --ocr=off`, the second is `parse` without an option and with the bundled engine and the page structure models installed.

| Part | `--ocr=off` | Default |
| --- | --- | --- |
| Text, 253 pages: correctness | 0.802 | 0.877 |
| Text: reading order | 0.599 | 0.804 |
| Text: faithfulness, the combined score | 0.736 | 0.854 |
| Formatting, 241 pages | 0.579 | 0.754 |

Tables from structure tags cannot be measured with these collections, because their single pages were taken out of the original files and have mostly lost the tags. In 602 PDF files drawn from Common Crawl, 37 percent had a structure tree that could be used and 17 percent had tagged tables. The rules of section 4.2 were developed on 253 further files with tagged tables. Of 150 of these, read for the first time with an earlier state of the rules, 36 changed pages were looked at: about 25 were better than without the tags, 7 were no different and 4 were worse. This is a judgment by eye of an earlier state and not a score.

**Tables on web documents.** The collections above hold few authors, and rules made by looking at their development half can fit those authors only. Since December 28 the rules for ruled tables are checked on 872 tagged PDF files from Common Crawl. The tags are removed before the page is read and then serve as the answer. A table counts as right only when it holds exactly the words, rows, columns and merged cells that the author marked. At most three tables of one file count. One tenth of the files, chosen by a hash of the name, was kept apart and only counted.

| Tables entirely right, `--ocr=off`, no models | Before | After |
| --- | --- | --- |
| Files used for development, 3,747 tables | 50.5 % | 63.6 % |
| Files kept apart, 410 tables | 49.4 % | 62.4 % |

Part of the rest is no error of the reader: some authors mark a form, a page heading or several tables as one table. By the way they are drawn, 77 percent of the tables with a full grid are right, and 17 percent of those without any line.

### 7.17 Filling a schema, 2026-12-28

[ExtractBench](https://huggingface.co/datasets/llamaindex/ExtractBench) (Apache-2.0) has documents, each with a JSON Schema and the values that belong in it. Its short documents were used, which have at most 10 pages. Documents are of one type here when their schemas agree by at least half. The types were divided into two halves by a hash of their field names, so that no type of the held-out half was seen in development: 18 types for development, with at most 5 documents of each and 71 in all, and 19 types with 119 documents held out. The logistic functions were fitted on synthetic pages only. A value counts as exact when it equals the true one after the comparison that the benchmark prescribes for its type.

The table gives means over the types, so that a type with long tables does not outweigh the others. `Exact`, `wrong` and `empty` divide the fields that have a true value. `Right` is the share of exact values among all values given. `Filled in` is the share of values given where nothing belongs. F1 is the value score of the benchmark.

| Development half | Exact | Wrong | Empty | Right | Filled in | F1 |
| --- | --- | --- | --- | --- | --- | --- |
| Default | 47.8 % | 10.2 % | 42.0 % | 72.1 % | 9.5 % | 0.600 |
| `--fast` | 27.6 % | 8.5 % | 63.8 % | 58.9 % | 10.4 % | 0.444 |

A result with every field empty has an F1 of 0.195 on the development half, because fields without a true value count. Over all fields of the development half, without regard to types, 77.1 percent are exact, 4.2 percent are wrong and 91.7 percent of the values given are right. Most of these fields are cells of long tables.

Every value given was a run of words of its document. Of the true values that were not given, about three quarters stand in lists whose table was not found or not mapped.

**Confidence.** The share of right values by the confidence they were given, over all values of the development half.

| Confidence | Single values, default | Single values, `--fast` | Table cells, default | Table cells, `--fast` |
| --- | --- | --- | --- | --- |
| 0.9 to 1 | 81 % of 428 | 71 % of 328 | 98 % of 1,351 | 99 % of 765 |
| 0.8 to 0.9 | 73 % of 322 | 44 % of 73 | 99 % of 8,555 | 99 % of 6,316 |
| 0.7 to 0.8 | 53 % of 210 | 21 % of 33 | 79 % of 281 | 98 % of 813 |
| 0.5 to 0.7 | 35 % of 176 | 8 % of 12 | 81 % of 473 | 80 % of 267 |

The confidence of a single value is too high. On the synthetic pages it was fitted on, 95 percent of the values with at least 0.9 were right. `--certain 0.8` withholds the values that are right less often than not.

**Review marks.** The values that carry a reason in `review`, over the development half without regard to types.

| Values | Without a mark | Right | With a mark | Right |
| --- | --- | --- | --- | --- |
| Single values, default | 828 | 75.6 % | 421 | 48.0 % |
| Single values, `--fast` | 437 | 64.3 % | 75 | 36.0 % |

Table cells without a mark were right in 98.7 percent of the cases by default and in 99.3 percent with `--fast`. Cells with a mark were right in 76.2 and 82.3 percent. A quarter of the single values without a mark are wrong, so a missing mark is no proof.

**Time.** Filling the schema takes 35 ms of processor time per page after OCR and 19 ms with `--fast`, including the reading of the layout file. The parse is additional.

**Learning.** The 8 development types with 5 documents each were filled after learning from other documents of the same type.

| Corrected documents | Exact | Wrong | F1 |
| --- | --- | --- | --- |
| 0 | 42.3 % | 11.8 % | 0.513 |
| 1 | 46.7 % | 10.5 % | 0.556 |
| 4 | 48.3 % | 11.3 % | 0.569 |

After learning, the corrected documents are read again, and a field keeps its learned captions only where they gave more right values there. The place of a value on a printed form fills only fields that would stay empty. The documents of one type share an issuer in most cases, so that these numbers do not say what learning brings for documents of another issuer.

**Without a schema** 39.5 percent of the true values stand in the result on the development half, and 30.8 percent with `--fast`.

`tools/bench/pointing/` holds the scripts, and its README names the steps.

### 7.18 Page layout model, 2026-12-28

PP-DocLayoutV4 replaces the Heron layout model. It needs more processor time. Ten native pages were parsed by both programs by turns, with one worker and in four rounds:

| Processor time per page | Heron | PP-DocLayoutV4, 8 bits |
| --- | --- | --- |
| `parse --structure=all` | 2.30 s | 2.69 s |
| Of which the structure stage | 1.25 s | 1.64 s |

Wall time showed no clear difference. The computer was busy with other work during these runs.

The model is published in two files, one in floating point and one with convolutions in 8 bits. Both read 428 pages from the training part of DocLayNet, whose regions were marked by people. This compares the two files alone. The parser takes no part in it. A region is found when the model marks one of the same kind there and the two have at least half of their joint area in common.

| | Floating point | 8 bits |
| --- | --- | --- |
| Agreement per page (F1) | 0.8410 | 0.8365 |
| Regions of the page found | 0.8809 | 0.8795 |
| Regions of the model that are right | 0.8471 | 0.8463 |
| Processor time per page, model alone | 1.51 s | 1.00 s |
| Size of the file | 137 MB | 63 MB |

The difference in agreement is 0.0045 with a standard error of 0.0028. The parser uses the 8-bit file. On the development half of the two collections of section 7.12, read with `--ocr --structure=all`, `layout` scored 0.7869 and `layout2` 0.9063. With the regions of the floating-point file the same pages gave 0.7920 and 0.9091.

### 7.19 Charts, 2026-12-28

Charts read from their drawing, without a model. The first collection of ParseBench checks single values of a chart, the second compares complete data tables.

| | Development half | Held-out half |
| --- | --- | --- |
| Single values (`chart`, 270 pages of the development half) | 0.604 | 0.482 |
| Complete tables (`charts`) | 0.649 | 0.562 |

A page whose chart is a picture counts in these figures. The reader does not read pictures of charts, so such a page scores what its text gives.

**Error of measured values.** The second collection says for each reference table whether the page prints the numbers. Where it does, the values were compared twice: as the page is, and with the printed numbers hidden, so that every value had to be measured. A value counts as off when it differs by more than 2 percent and the rounding of the printed number.

| Development half | As the page is | Numbers hidden |
| --- | --- | --- |
| Printed values that differ | 1.0 % of 2,428 | |
| Measured values that are off | 10.7 % of 460, in 25 charts | 5.1 % of 1,996, in 97 charts |
| Bars | 5 of 144 | 10 of 1,100 |
| Lines | 41 of 300 | 41 of 457 |
| Pies | 2 of 4 | 4 of 33 |
| Stacked bars | 1 of 12 | 46 of 398 |
| Measured values that differ by more than 5 % and the rounding | 4.1 % | 2.7 % |
| Measured values that differ by more than 20 % and the rounding | 0.7 % | 1.3 % |

The mark `~` says how a value was obtained. It is not an estimate of its error, and the program does not state one for single values. The values that are off with the numbers visible stand in 6 of the 25 charts. A value was compared only where the names of its category and series agree with the reference, so a value under a wrong name is not in these figures. A measured value should be checked against the page before a decision depends on it.

With the numbers visible, 41 of the 49 values that are off are points of lines on two pages of one report. Whether the reader or the reference is right there is not settled. `review/frontier/README.md` states what was observed.

**Charts with known data.** `tools/bench/chart_synth.py` draws charts of 16 kinds with matplotlib, LibreOffice, ECharts and Vega. Of the 6,611 values of 384 charts, 98.8 percent were found and 99.3 percent of the values written were right. The reader was developed with these charts. `tools/bench/chart_zero.py` tests zeros and missing values with the same programs and Plotly, among them pages with a 0 that means something else. No missing value was written as a zero.

**False charts.** No chart was found on 256 text pages, and two on 211 pages of tables. Both are charts.

**Words.** 1,651 tagged PDF files from Common Crawl hold 6,210 tagged tables. The parser found 475 charts in 81 of these files, and no tagged table lost a word to a chart. On the 203 pages of the development half on which charts were found, every word belongs to exactly one element.

**Time.** Working out the charts takes 1.2 ms per page at the median of 258 chart pages, 27 ms at the 95th percentile and 473 ms at most, on one processor core.

### 7.20 Vertical writing, 2026-12-28

Of 990 pages with Japanese or Chinese text, drawn by a random number from the [CC-MAIN-2021-31-PDF-UNTRUNCATED](https://digitalcorpora.org/corpora/file-corpora/cc-main-2021-31-pdf-untruncated/) collection, 41 hold at least 20 characters set from top to bottom, and 16 hold more of them than of other text. Before this step was added, the parser wrote most of these pages as single characters in the wrong order. The pages were read by eye, with the order of the blocks drawn on them; there is no reference text for them. Faults that remain are small reading aids beside the characters, which are separate blocks, and tiers divided by printed rules, which can be reported as a table. No character was lost or added on these pages or on the 1,637 files of the sweep. Two of the 1,011 text and table pages of ParseBench changed. These figures come from the branch on which the step was written.

### 7.21 Covered and repeated text, 2026-12-28

Of the 10,027 single pages from the first collection that were used to fit and choose the trees, 79 hold words under a box painted over them, and 23 hold words printed twice in the same place. Before this step was added, the covered words were written like any other text and the page was reported as needing no review. Most of them are old dates, page numbers and template text that the author painted over. About 40 of the cases were compared with the rendered page, and none of the words set aside could be read there. The mark for a dark box was written on three of the pages. Fourteen small files were made to test the step. In eight of them a name is hidden by a black or white box, drawn on the page or added as an annotation. Librarian writes the hidden name in none of the eight, PyMuPDF4LLM and LiteParse in seven, and OpenDataLoader without its model service in all eight. On the 1,637 files of the sweep no character was lost from the record of words.

For blackened scans, 393 documents with 1,662 pages from the [Industry Documents Library](https://huggingface.co/datasets/pixparse/idl-wds) were read with local OCR. They hold black panels, pen strokes and dark edges, but no blackened passage was found among the hits. A first version marked bars on seven of the pages, all wrongly. The rule of a full rectangle on light paper removed these and kept the marks on the three scanned pages of ParseBench that have blackened passages. Drawing the scans that carry an earlier text layer did not change the time for the 1,662 pages without OCR, which was 17.6 seconds.

## 8. Rules for changing the parser

These rules are stated in `AGENTS.md` and apply to every change to reconstruction.

1. Measure on more than one document. Do not set a threshold to suit one document.
2. Run the benchmark of section 7.1 and read both halves. Do not examine individual holdout documents.
3. Run the sweep of section 7.4. It must end with no crash, no timeout and no accounting failure.
4. Keep test documents and the outputs of other products outside the repository.

## 9. What the parser does not do

- **Drawn minus signs.** A minus sign that a file draws as a line or a filled box, not as a character, is lost without a report, and the amount appears without its sign.
- **Scanned and mixed pages.** Both can contain unreadable tables, images or text. An unread raster region receives the `ocr` tier even when other parts of the page have native text. A region yielding words is reported for review. A region yielding no words requires visual inspection or table review. Section 4.1 describes the region limits.
- **Pictures.** The parser reports each picture’s position and, with the images option, saves the picture. A fast cleaning job also publishes a local copy of the printed illustration. Model descriptions of PDF pictures are outside this pipeline.
- **Charts.** Charts that are images, that are scanned, or whose labels are drawn as shapes in place of text are not read. Scatter plots with a label for each point, box plots, floating bars, maps and three-dimensional charts are not read, or only in part. Bars drawn over each other from the same base can be taken for a stack, and their values are then wrong. A line painted dash by dash as separate shapes is left out. A chart next to another one with a legend can take over names from that legend where the colours agree. A chart whose axis has no numbers and whose marks carry none has no values to read. Categories and series are written without a name when none was found.
- **Tables without ruled lines.** Without `--structure` these are the least accurate result.
- **Bold lead-in lines.** In a document without bookmarks, a short bold line above a paragraph may be labelled a heading.
- **Fonts without a Unicode mapping.** A page is assigned to `ocr` when more than 2 percent of its characters are undecodable or more than one fifth are private-use code points. With local OCR such text is read from the rendered page, as section 4.1 describes. Without it, the text is lost, and a font that yields wrong but valid letters is read only as section 4.1 describes: when it names its glyphs, when their shapes are Latin, Greek or Cyrillic letters, or when a known code page gives the letters. Any other font whose words spell no known language is reported and written as the file gives it. A font with fewer than 40 letter pairs is not judged, and neither is a font for numbers or signs. Older fonts for Bengali, Hindi and other languages of India with keys other than those of Bijoy and Kruti Dev are not decoded.
- **Structure tags.** Only tables are read from the tags of a tagged PDF. Its headings, lists, reading order and descriptions of pictures are not used.
- **Redaction.** The parser does not remove anything from a file, and it is not a check that a file was redacted properly. In a scan, text that is only partly blackened can still be read by OCR. A photograph or a pattern laid over text does not count as a box.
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
- **Images.** An image file gives no text without a local OCR engine. HEIC, JPEG 2000 and camera raw files are not read.
- **Other formats.** Section 4.4 states what is left out. The pipelines of `clean` read office files with their own extraction, and not with this parser.
- **The pipelines of `clean`.** The fast pipeline reads scanned pages as described in section 4.1. Its Markdown edition uses actual figure crops and combines grouped column labels into one Markdown header when the table body is a regular grid. Parse output and the source layout retain merged cells. The background image of a searchable page stays in the source record. A captioned scan can be included when a separate figure crop is unavailable. It cuts the Markdown into sections at its headings, and keeps tables, code, equations and picture marks as they are; see section 9.3 of the terminal reference. The editorial and archival pipelines do not use the parser. The editorial pipeline renders and reads every page as before.

When an authored figure caption introduces screenshots and their labels, OCR can group the menu text into apparent table cells. The reading edition can show the printed illustration with its native callouts. Repeated numerical values in different rows keep their table representation. In the retained layout, `reading_figures` links the caption, crop and selectable labels to the measured elements in `document.elements`. Those elements keep their original cells and word references.

For a captioned, ruled figure with native labels, the reading edition checks whether filled and unfilled cells in the same row carry the visual meaning. When the grid interior contains only those graphical states, it preserves them in the printed crop. Explanations beside the figure keep their selectable text and source coordinates.

## 10. Work not yet done

1. Description of the pictures on pages routed `vision`, and a reading of the pages routed `ocr` that local OCR does not read. The page structure models of section 4.3 in the graphical interface and the fast pipeline.
2. Passing the editorial pipeline of `clean` through the parser, so that pages reconstructed deterministically are not sent to OCR or to a vision model. The fast pipeline already takes a PDF from the parser.
3. Use of the readers of section 4.4 in `clean`.
4. Editing of a document block by block on the layout model, in the terminal interface.

