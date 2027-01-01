# Librarian

Librarian turns documents into searchable Markdown editions on your computer. Open a library in the Mac app, a local browser, a private Cursive Portal or the terminal. All four use the same Rust program, workspace, queue and source records. Version 0.1.0 is a development build.

The experimental branch documents its [CPU benchmarks and limits](https://github.com/nampara-ai/librarian/blob/5e01991435a0a44d0c903a0efd57cceac7e8bd2b/review/cpu-recheck/README.md) and [supervised review protocol](https://github.com/nampara-ai/librarian/blob/5e01991435a0a44d0c903a0efd57cceac7e8bd2b/review/teacher-trial/PILOT.md). Those measurements cover the standalone parser on the hardware named in that report. Studio and packaged builds need their own checks.

See the [December 2026 parser comparison](docs/PARSER_COMPARISON.md) for local timings, scores, coverage and known omissions.

Use the [archived comparison guide](tools/bench/comparison/README.md) to run `dp_pair.py` against published Nutrient Markdown or `trial_parsebench.py` against Nutrient DWS Agentic on three ParseBench v1 tasks. Stage the public inputs separately. Only aggregate holdout results are for reporting.

## Functions

| Function | Description |
| --- | --- |
| Extract locally | Keep the original, publish Markdown and index the edition for search. This uses no provider |
| PDF layout | Read a PDF, or with `parse` an office document, web page, book or mail message, locally and write Markdown and a JSON layout map. Local OCR is optional. This creates no library entry |
| Clean with AI | Use the saved provider and processing settings to edit, classify or read images. Provider requests can cost money. New configurations use the fast pipeline |
| Settings | Choose the provider, key, models, image reading, processing, limits and local engines of a trusted profile, and send the billed connection check. Use Settings in the Mac app or Setup in the terminal |
| Search | Find a published passage, read its accepted text, and check a quotation or table cell against its source in the retained original |
| Export | Write a finished edition as Markdown, plain text or an Open Knowledge Format directory |

## PDF Studio

**Text decoding.** `rip` and `studio inspect` list `replacement_character_pages` for visible transcript blocks and cells. `studio transcript` and `studio export` accept `--fail-on-replacement`. It stops publication if the selected output contains U+FFFD. Export checks the selected edition. Correcting or hiding a block can clear the warning. An intentional U+FFFD also triggers it. Check the source for omissions and wrong letters even when the list is empty.

**Inspect a reading in Studio.** A dashed outline shows keyboard focus. A blue card highlight means Studio found the position in the PDF. For an unresolved pair, **Page shown** confirms that position. **Unaligned** means Studio lacks a reliable match to editable text. Compare both readings with the page. **Mark inspected** removes the pair from **To inspect** and leaves the saved text unchanged. Use **Reopen** to return it to that list. **Accept checked** still acts on editing questions checked in other views.

A hidden OCR layer can place a small raised character above its line. Studio uses the two adjacent words and the printed position to place it. A raised dot or ring in scanned prose can carry a `raised_mark` finding with its page, passage and original word slot. Focused rereading can spend a spare check on a detailed crop when the page's overlay survey permits it. A separate one-to-three-digit reading between the same two printed words stays in the evidence for review. Check the original before editing a note number. No number is inferred from another part of the page.

Open the PDF for a fast first pass. Studio reports pages that still need OCR. When exporting in the Mac app, choose **Apple Vision first…** to gather missing readings or **Export anyway…** to keep the partial text. A local model can compare readings once they exist. If Studio flags unsupported source words in an older project, import its retained `source.pdf` into a new project and use the old copy to review your edits. Keep all project files private.

The fast PDF parser uses neighboring lines to check uncertain table cells and headings. It can separate statements with repeated year labels and keep response columns empty on captioned forms. These checks use the words, measurements and decision trees already in the parser. They require no OCR engine or model installation.

On statistical tables, Studio can pair a ruled header with aligned records below it. Check the column groups and totals against the page, especially where the source splits a wide table across pages.

If a contents line ends in dots or a damaged page number, try a focused OCR reread. A number found beside the entry stays a manual choice. Check the scan before accepting it.

On tables with horizontal rules, Studio can use repeated right-aligned values to locate columns. A caption or a source note outside the data stays editable separately. Check the units and any printed footnote numbers before quoting a value.

Studio preserves a raised footnote number inside a table when the PDF measured the digits above the baseline and the cell still matches the source words. Your own edits stay literal.

Studio can read a series of figures even when its column dividers stop before the first or last record. The printed headings and repeated numbers must agree on where the columns go.

On a page with stacked tables, Studio can separate columns even where one group lacks internal dividers. Every panel must confirm the same positions. A short row keeps its empty cells.

Studio keeps dates together in the row label when a clear gap separates them from the figures. A printed `x` among aligned measurements stays visible as `x`.

On scanned English prose, Studio can use repeated phrases to find damaged words. It asks the optical reader for a fresh look and keeps the source reading available.

Studio checks for native text hidden behind a later page fill. If an older project exposes such text, inspect the original PDF and import it into a separate project before exporting or using a model. Existing copies can still contain hidden text.

See the [Studio benchmark](docs/STUDIO_BENCHMARK.md) for separate counts of ordinary exports and internal working copies, scores by document split and instructions to repeat both runs.

Use `studio export PROJECT -o FOLDER --progress` to follow source checks, image preparation and saving. Read the final JSON on stdout and drain progress on stderr while the job runs.

Review separates open questions from saved marks and source inspections. If you edit a block by hand, you can still record a check of its original OCR readings when Studio can identify the pair. In the terminal review, press `u` for Evidence and `i` for inspection status. The [private inspection guide](docs/STUDIO_SESSION.md#private-ocr-inspection) covers `studio plan --include-alignment`, `studio inspection` and the project’s `inspections.json`.

Studio can recheck a possible scan artifact at the left edge of a page. A dark binding can look like an opening bracket. Check the printed word before accepting any change to punctuation.

In a scanned book, Studio can use matching printed titles and page numbers to check heading levels. The reading edition shortens long dotted leaders. The transcript keeps the dots.

In the terminal, **Reread locally → Selective** runs local OCR on unread image regions likely to contain text. Some images may remain unread. **Reread locally → Structure** uses installed models to infer layout and tables from existing words without OCR.

Preview the work with `librarian studio reread book.librarian --mode selective --plan-only` or substitute `--mode structure`. Replace `--plan-only` with `--output copy.librarian` for a new project outside the original. Both modes run without a cache and reject `--fresh`. They skip protected and sensitive pages and retain them in the copy.

Studio can classify a scanned title at the bottom edge as a footer when established footers on both sides support it. Check the transcript for running matter omitted from the reading copy.

A printed price column can continue below the item grid. The native reader checks the closing rules, aligned labels, currency signs and column edges. When the evidence agrees, the item headings stay over their own columns and a separate two-column table holds the summary. Its first amount is data. A blank amount stays blank. The final open row requires two borders ending together at a plausible row height. Labels must have space to their left and align with the prices. Empty spacing rows after the last item may be omitted.

On native pages without layout proposals, the parser checks numeric rows against the drawn columns before using whitespace to infer a table. For a ruled heading above unruled rows, each record must fit the leaf columns. The reader stops at a full-width separator and declines ambiguous leaf headings. An enclosing frame may surround the whole table. A competing grid, an overlapping figure or an unassigned readable word can prevent the join. When full-width backgrounds cover every row below a ruled header, the reader can use the backgrounds to separate records in a tall cell. The boundaries must agree with the drawn columns and cell edges. Each row needs a label, and two rows must show separate numbers in one original cell. With two levels of ruled headings, a period can stay over several columns when distinct years span the same repeated measures and all words fit the painted rows and heading cells. The reader can restore a raised number after a short native cell label when the number and label came from the same line and no column rule separates them. A numeric label outside a dated group cannot establish a measurement. The reader declines to split the background bands when a wrapped label or multiple separated amounts conflict with the proposed rows. A repeated heading can be removed across a page break only when the heading rows form a prefix. Data between section headings stay in the reading copy.

For managed engines, `engines install` stops on an unrecognized or missing archive checksum in an existing manifest. Keep that engine folder and move it aside before reinstalling the pinned version. The installer can still update recognized versions listed for upgrade.

Every reread copies the full PDF. Its raw transcript can include text from before manual edits. Keep the copy private. Every child with retained PDF readings uses PDFium to check for later fills. This includes pages outside the work plan and saves with no OCR work. Scan replaces the selected pages with new readings of rendered pixels. If the check fails, inspect `source.pdf` and import a new project. Saved inspection IDs in `inspections.json` carry over. Only matching pairs appear as inspected. `studio clean --reread` includes `detached_pages` in the result when a continuation was removed.

During `studio reread --progress`, the `saving` step has no page number. Wait for a successful exit before using the new project. With `--json --job-errors`, `refinement_check` and `protected_continuation` include the one-based PDF `page` that blocked the copy.

After any reread, check `detached_pages` in `reread.json` or **Check page breaks** in the desk. These list pages where a paragraph or table lost its continuation. The list can include an earlier page outside the selection. If detaching would change a protected page, the reread stops without publishing a child.

For a suspect text layer on specific pages, choose **Reread locally → Scan pages** in the terminal. Run `librarian studio reread book.librarian --scan-pages 12,20 --plan-only` before choosing a new project with `--output`. Check the copy’s `reread.json` for `scan_no_text` and compare those pages with the PDF. See [page replacement](docs/PDF_STUDIO.md#replace-selected-pages-from-visible-print).

On macOS, [Librarian Studio](docs/STUDIO_MAC.md) opens the same projects as the terminal. Compare the original PDF with saved text, draw picture regions, edit blocks and review suggested changes. Export the saved revision and check the edition separately.

Press `v` on terminal Home to open PDF Studio. On macOS and Linux, entering Blocks checks that the selected folder and block map still match the open project. If an image action detects a changed revision, a replaced project or an incomplete publication check, Studio reports it and tries to reload without repeating the action. It keeps the source PDF, raw Markdown and editable blocks in a project outside the library. Edits change project history and leave the PDF untouched. After a successful save, undo or redo, the terminal block editor displays the committed revision directly. If another operator saves after you, your next change stops on a stale revision and the editor reopens the project. Check the reopened text before trying again. On a disconnected Mac, use the [restricted Studio kit](docs/STUDIO_OFFLINE.md) and run `./librarian` to open its desk. The existing full CLI keeps all library commands. When staging an image for an open document, pin `studio image PROJECT FILE --revision REV` to its displayed revision. [Terminal review](docs/PDF_STUDIO.md#review-and-mark-readings) separates saved evidence from your current marks.

In `studio review`, press `m` to group occurrences with the same current and proposed text. Check each occurrence separately. On Mac, select a table cell directly or enter a row and column. An illustrated cell shows the printed symbol until you replace it with edited text.

For printable PDF widgets that the form survey skips, the parser records the count in the page’s routing reasons and raises the route to at least review. This identifies a possible omission. It does not reconstruct the missing appearance. The positioned page record includes `omitted_printable_widgets` when the count is positive. Library extraction also records a finding for that page, even if it has other OCR reminders. Reimport the original to use the revised survey. Studio inventories overlays separately. Pixel-only reading does not run the survey.

Use `studio forms PROJECT [--page N] [--revision REV]` for the original PDF widget inventory. `studio forms-schema` prints the report schema. Only `studio forms PROJECT --page N --include-values` requests stored data. Keep this private output separate from exports. Compare each value with the page image. Studio does not edit PDF form fields or verify signatures.

**Printed captions.** `studio forms PROJECT --page N --captions` adds tentative links between original text or choice controls and isolated printed labels. `caption_hint.word_indices` refers to zero-based words in that page of the original `blocks.json` input, bound to `base_blake3`. `placement` describes the label relative to the control. `caption_status` reports whether the page was inspected. An inspected page may yield no links. A split label or a nearby checkbox or radio option can make a link ambiguous. Crowded, covered or unsupported material can also prevent a link. The report never adds fields to ordinary tables or edits printed text. Stored values still require a separate `--include-values` flag. Check each link against the original page.

In [Librarian Studio for Mac](docs/STUDIO_MAC.md), choose **Reread** and **Review plan…**. Inspect listed pages in the original before saving a new copy. Selective reads likely text in unread images. Structure requires local layout models and runs without OCR. Choose **Open page in copy** to inspect a listed result. **System check** reports the installed helpers.

The review records whether each completed model comparison was new or reused at cleanup. In the Mac review panel, **Held for review** groups unmarked model holds and readings that require a source check in either direction. Older editions can omit the cache detail.

Use `studio check-held PROJECT --edition EDITION --plan-only` to see which PDF pages contain open holds. Omit `--plan-only` to check those pages with fresh local OCR. This read-only check leaves the proposal and all review decisions alone.

If both possible selections would be held for a source check, `studio clean` skips that comparison and leaves the question open. `coverage.inspect_source` counts these questions separately from eligible comparisons and manual-only questions. `review.json` records `unscored` as `both_require_review`. The saved assessment has no model preference. The session origin is `inspect_source`. Unmarked questions appear under **Held for review** and in the default `studio check-held` scope. Clearing a prior human mark reopens the source check when both choices still require inspection. The saved assessment stays intact.

In `studio check-held` reports, a `no_distinct_match` result can carry a `reason`. The value `matches_current` means the OCR word matched the current text at a reciprocal, conflict-free location. The location uses the zero-based `original` and `optical` word slots. The value `ambiguous` includes conflicting or overlapping readings. The value `unlocated` means no usable position or counterpart. A nearby split fragment can prevent a match. This check uses the measured ink of upright words when available. A missing sighting stays unlocated even if the source already records a conflict. An older result without this field is unresolved. Repeating the same OCR reader does not independently verify the word. The command never accepts a change.

The standalone scorer accepts candidates of up to 256 model tokens, including context. Longer inputs go to review without truncation. Replacing the scorer or its weights causes a fresh comparison on the next run.

On an attached edition, open **Held for review** for model preferences that need inspection. Choose **Manual checks** for unmarked questions the edition reserved for a person. **Human assessment** also lists items outside these two checks. Numbers and ambiguous readings still need a person to compare the print. Checking one group preserves the other group’s evidence until the sheet changes. When both readers locate the same word and disagree, select **Inspect OCR disagreement** for a single conflict or **Next OCR disagreement** to cycle through several. This moves to the source without checking a box or editing the document.

Choose **macOS Vision** or **Paddle OCR** to check eligible words on this Mac. Run both to compare their findings on the same cards. Paddle requires a kit with its text models. Studio checks the kit before the first Paddle pass. It never downloads a reader or switches readers on your behalf. Inspect the print before deciding.

Focused OCR also checks damaged page references in a scanned back-of-book index. A second reading that preserves the digits and punctuation can become a manual choice. Compare it with the printed page before accepting.

Pass `--json --job-errors` before a single PDF `rip` or `studio doctor`, `image`, `reread`, `check-held`, `clean`, `verify` or `export` to request a short failure code. The flag leaves normal results unchanged. See [PDF Studio](docs/PDF_STUDIO.md) for the response format.

On linked, equal-sized pages from different originals, two pictures without text can share a place in the comparison when the same crop occurs exactly once on both pages. This keeps an inserted paragraph from moving a comparison to the next logo. The position does not identify the artwork. Inspect changes to the source pixels and check tentative page links.

Studio checks whether later drawing operations hid a text object. A set of closed, unstroked shapes can share one large bounding box. The reader checks the individual shapes before spending its pixel budget when it can verify the entire path in page coordinates. The check uses the full rounded preview window, including its four-pixel margin. If geometry or raster inspection exhausts its budget, a single `--json --job-errors` import stops with `cover_budget` and a one-based `page`. Inspect that page in a private copy of the original. This check cannot certify a redaction.

`studio compare LEFT RIGHT` reports up to twelve disjoint locations per changed page pair on the original unaligned raster grid. Each location includes a half-open pixel box, a rectangle in PDF points from the top left, and a changed pixel count. An unchanged band can separate two locations. Every changed sample counts once across locations, including marks at the page edge. An incompatible grid has no pixel count. The report also identifies up to 24 matched pictures per page with changes inside the same original crop, plus a count of further matches. These counts can overlap. Stamps, fields and overprinted text can change the rendered crop even if the embedded image did not change. Use `--interactive` for the terminal view.

In a scanned table of contents, a page number that jumps backwards can prompt a focused reread. The two neighboring entries and matching headings must locate a unique destination. Studio checks the last printed number and its adjacent label in the scan. A matching optical reading can offer a missing digit or a page number split into two pieces for manual review. The predicted destination alone supplies no text. The check uses only remaining crop capacity and leaves the rest of that line untouched.

On macOS or Linux, run `studio verify-kit KIT --sha256 HASH` from a trusted installation to check a separate Mac Studio kit. Use the root folder containing `SHA256SUMS` and the independently approved SHA-256 of that file, in hexadecimal. Studio compares the inventory with the exact paths and bytes found in the copy. It refuses missing or additional entries, links, special files and commands without execute permission for the current user. It prints the inventory digest, file count and payload bytes on success. A mismatch stops verification. No program from the copy runs. The check covers the packaged files at read time. Verify the publisher, external models, licenses and runtime behavior separately.

**Printed index subjects.** Focused rereading can spend a spare crop on a damaged first word of a scanned index entry. It checks a single word against the print and looks for the spelling on another unprotected page in the same document. A matching reading is a manual choice. The check cannot change a neighboring subject or a page number. A single slash between two terms does not trigger the check. The current rule covers Latin words made of ASCII letters with stray carets or a pair of slashes. Other readings can still need manual comparison. At reread time the supporting occurrence must be a complete visible word outside edit history and sensitive pages. A joined fragment or a word generated by a model cannot supply that support. An inconclusive crop can be tried again. A retained alternative records what was read at that time. It remains a private manual choice even if the supporting passage is later edited.

**Link destinations.** The layout keeps the original annotation. Markdown can link a label to a document anchor, web address, email, FTP address or telephone number. Other targets and addresses containing control characters contribute only the printed label. Delimiters in a target stay inside the exported link.

**Printed table headings.** The reader checks where the printed dividers start and stop. A section label can span a closed band. A range can span smaller fields when both printed endpoints and the surrounding rows agree. A gap before a unit can stay inside a centered value. Inspect the PDF before using the inferred cells. The original word positions remain available.

**Merged table export.** Default Markdown preserves grouped headings as HTML. In styled reading Markdown, each projected heading keeps the measured emphasis, link labels and raised references of the cells in its path. Plain text still omits inline styling. Large tables in page order are written in one traversal. An out-of-order table retains the source order within each row. Both paths keep the original cell addresses, including the repeated headings of joined pages.

**Saving results in the terminal.** If the last step cannot save `parse-history.json`, choose **View results** to inspect the completed run, or **Retry saving history** to add it without parsing again. Keep the results folder even if history cannot be saved.

**Saving results in Studio.** When writing Layout history fails, the most recent unsaved entry stays in its workspace. Open the temporary entry to inspect the files and choose **Retry saving history** after addressing the error. The retry writes the history entry without running the parser. Keep the output folder. Closing the workspace or another failed history save replaces the temporary view.

**Saved parses.** A folder parse includes the reader revision in its settings. Changing that revision prevents reuse of an earlier result. Use a separate output directory to keep both readings. A saved Studio project retains its original addresses and editing history. Import a fresh project for a new reading.

**Reader memory.** `librarian parse folder -o results --jobs 1 --worker-memory-mib 768` lowers the automatic threshold for each reader to at most 768 MiB, including on retry. This sampled threshold can miss brief peaks and excludes other processes such as a separate vision server. With this option the supervisor aims to check every 250 ms using native resident bytes on macOS, anonymous RSS on Linux or PagefileUsage on Windows. It checks that each reader can be measured before assigning work. If two consecutive checks on a running job fail, the supervisor stops the batch and reports the missing measurements. It stops a reader above the threshold, finishes ordinary jobs and retries the affected file alone in a fresh process with one inference thread and one reading lane. A further failure with OCR or structure enabled can produce a limited reading without those models. Inspect the file’s `attempts` and `note` in the JSON report. Rerun with more room to complete a limited reading. A low threshold can also prevent the limited reading from finishing. A limited retry or incomplete OCR pass preserves a complete Markdown and layout pair when its saved digests still match the ledger for that source path and destination, even with `--replace`. If the PDF has changed, the files still describe the earlier revision. Choose a different output folder to keep an incomplete reading separately. Reusing a result requires identical source bytes, matching settings and program version, and a compatible reader. If the reader cannot inspect or read a previous file during verification, it stops that file’s retry before staging any replacement. A missing file or a confirmed digest mismatch still requires a new reading.

**Reader reuse.** The parser checks for finished pages before it starts another page reader. When no crop is requested, the legacy PDF pass can record image regions without sending an unrendered page to OCR. An unsuccessful requested render still appears in the unread page list.

**Parallel files.** Use `--jobs` to set the maximum number of concurrent files. The coordinator can lower it to fit the estimated free memory and a shared vision server. Without a memory estimate it starts one worker with one page reader. A worker can reuse local models across pages. After reading a PDF, the coordinator closes that worker, including on a failed read. A rendered PDF can affect substitute fonts in later documents in the same process. A new process isolates the next PDF and adds startup time to an uncached batch. A verified cache hit can keep the worker available. As files finish, the remaining workers and any ordinary replacements receive the same revised allowance. The estimates help schedule work. They cannot guarantee that a large page will fit.

**Reduced reads.** When a sampled memory or progress limit forces a reduced read, the saved layout summary and the command report include that limit. Review `degradation` and `unread_pages` before using the result. Retry the same output folder with enough memory and the required engines. A completed, unchanged output pair takes precedence over a partial retry.

**Linux limits.** When sizing a batch, Librarian checks the memory limits of the process and its visible parent groups. It considers the throttle and hard limits on cgroup v2 and any combined memory and swap limit on v1. It can count clean inactive file pages toward the estimate. Hidden host limits and other processes can still reduce the available memory after startup.

**Incomplete readings.** The full terminal command `librarian --json parse folder -o results --ocr` reports a `status` for each file. `parsed` means the parser knows of no skipped work. A file can still require review. `failed` means it could not publish the requested result. `degraded` keeps a partial reading and returns exit code 1. Read `degradation`, `unread_pages` and `note` before using it.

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

Import requires PDFium. By default `rip` reads the PDF text layer without running OCR. For scans, add `--ocr missing` to read raster regions that lack usable words. `studio doctor` lists OCR and structure assets without running the readers. The restricted Mac package uses its Apple Vision helper for automatic recognition.

Replace the quoted paths and choose output folders that do not yet exist. Use `studio desk` to edit blocks and undo changes. Exit the editor, review competing readings, then export the current revision as Markdown with local images and a receipt.

```sh
./librarian rip "/path/to/source.pdf" --output "draft.librarian"
./librarian studio inspect "draft.librarian" --page 1 --words
./librarian studio desk "draft.librarian"
./librarian studio review "draft.librarian"
./librarian studio export "draft.librarian" --output "reviewed-edition"
./librarian studio verify "reviewed-edition" --project "draft.librarian"
```

Optional local AI compares alternative readings. It cannot recover text absent from all readings. For inference on this computer, supply a local GGUF model. The bundled `librarian-rank` scores the two candidates without generating text. Builds with chat support also accept a local `llama-server` executable or an approved private service. This path does not use the saved provider. Choosing a service token disables reuse and storage of model decisions in the project cache. It writes a separate edition and a proposed patch without applying the patch to the project.

```sh
./librarian studio clean "draft.librarian" --model-file "/path/to/model.gguf" --profile likelihood --output "ai-edition"
./librarian studio review "draft.librarian" --edition "ai-edition"
```

Run `librarian studio schema` for the running worker’s block and patch schemas. A project keeps the schemas from creation. Use the live patch schema for new operations. `insert_crop` takes a new `id`, `page`, `bbox` and `alt`. The initial rectangle selects part of the original PDF and places the picture. Use `crop` to change the source and `place` to move the result. The session `schema` action and page-scoped `markdown` require a revision. In Compare, Read and Transcript show saved text for the current PDF page. A preview stops at the page boundary.

In terminal review, `u` switches between questions and read-only Evidence when both are available. `f` cycles filters. Pending hides marked and selected questions. Inspect unaligned evidence with `studio plan PROJECT --include-alignment`. Keep those readings private. When two readings are plausible, a saved model preference can appear as `held` with a final decision of `review`. For candidates from OCR, the document or the English lexicon, Studio holds either model choice if the readings differ only by one inserted or deleted letter. Verify the source before choosing.

The `rank-only` build limits AI comparisons to local likelihood scoring. Stage it with `--rank-only` and `--inference` in `tools/package_studio.py` or `tools/package_workbench.py`. Both packagers accept `--structure-engines PATH` to include ONNX Runtime and the layout and table models. Add `--paddle-engines PATH` alone or alongside that option for the PP-OCRv6 small text detector and recognizer. Point it at the unmodified `engines` directory from `librarian engines install`. The kit includes one shared ONNX Runtime. For a second reading of held words, use `studio check-held PROJECT --edition EDITION --reader paddle`. The check makes no edits. Use `studio doctor` to check the installed mode. The Mac app checks the files listed in its Runtime inventory and rejects unexpected entries. Keep the original PDF, unreviewed `raw.md`, review records and receipts in working storage. A receipt can include source and edit details even for a text-only export.

In the desk, Ctrl+E or F2 applies a text draft. Ctrl+D or F3 saves a separate copy. Esc asks before discarding a changed draft or pending review selection. In review `p` saves the full source page, Page Up/Down scroll, and `s` selects eligible suggestions across filters after confirmation. **Check a saved edition** compares an edition with the open project.

`studio verify EDITION [--project PROJECT] [--expected-receipt HEX]` checks the exact file inventory, BLAKE3 digests and proposal consistency. `--project` also matches the source, original blocks and active revision and replays the proposed changes. A changed mark can block application without changing the text revision. Verification rechecks the receipt at the end. With `--project`, it checks all files and image digests after opening the project, then rechecks Markdown and proposal files by path. The command does not lock the edition. Keep it closed in other editors during verification. Store the receipt digest separately. Verification cannot establish authorship or transcription accuracy.

Studio stops `studio export` and `studio clean` by default for redaction marks, covered words, text on a blank preview or missing or incomplete annotation surveys. Inspect `sensitive_pages` with `studio inspect`. Use `--sensitive-copy` for an internal working copy only. That option permits model requests during cleaning and leaves the content intact.

On forms and marked pages, compare `edition.md` and its pictures with the PDF. `text.md` can omit answers, handwritten marks and signatures. Review the coverage lists in `receipt.json` for annotations, hidden text risks and incomplete inspections. The project retains the original PDF. Text under a mark can appear in an export. Treat all outputs as sensitive. [Coverage details](docs/PARSING_FOUNDATION.md#form-and-annotation-coverage)

For `studio clean` and `studio export`, `--image-workers 2` lets a second local PDFium process prepare the next full page of illustrations. The default is `--image-workers 1`. The extra process needs page reuse, a PDF no larger than 32 MiB and at least two page runs with a later full-page job. It consumes additional memory. A single picture can require a full page when the crop covers the page or the caption check needs pixels below the picture. The main process handles direct crops, encodes images, checks the project and saves the edition. `helper_renders` counts full pages supplied by the extra process. The option is independent of `--audit-workers` and model threads. If the image helper fails, publication stops. Retry with one renderer and a new output folder.

During `studio audit` and `studio export`, Ctrl-C requests a stop even when progress output is off. A local render already underway may finish first. Export checks again before publishing the folder. Once the folder has been installed, check it with `studio verify` if the terminal closes before confirmation.

For a multi-page PDF with embedded OCR, `studio audit`, `studio clean` and `studio export` accept `--audit-workers 2` to run two local ink renderers. The default is one. The extra renderer uses more memory and only runs on PDFs up to 32 MiB.

Check uncertain text against the PDF even when Studio reports no structural findings. The [PDF Studio guide](docs/PDF_STUDIO.md) covers all Studio commands and file formats. To connect an editor, use `studio session draft.librarian` and the [session protocol](docs/STUDIO_SESSION.md).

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

The earlier Python and Swift application, version 1.10.3, remains under `src/`, `apps/macos/` and `tests/`. The workflows "CI" and "Mac App" cover that application. The Python package uses its own description and excludes the Rust build tree from its source archive. Its documents are [docs/LEGACY_README.md](docs/LEGACY_README.md), `docs/API.md`, `docs/ARCHITECTURE.md`, `docs/DEPLOYMENT.md`, `docs/OPERATIONS.md`, `docs/OKF.md` and `docs/EDITORIAL_EVALUATION.md`. The current Mac app lives in `apps/librarian-desk/` and is built with `tools/package_desk.py`.

## Installation

The [Librarian terminal builds](https://github.com/nampara-ai/librarian/actions/workflows/rust-foundation.yml) workflow targets macOS on Apple Silicon and Intel, Windows x64 and Linux x64. Each build produces `librarian-TARGET.tar.gz`, or `librarian-TARGET.zip` for Windows, with a `.sha256` file beside it. The archive holds the program, an `engines` folder with PDFium, ONNX Runtime, the two OCR models and a private LibreOffice, and the reference as `README.md`. Use a build that has the `gui` command. Unpack the matching archive and keep the executable beside its `engines` folder. In the examples below, use `./librarian` on macOS or Linux and `.\librarian.exe` on Windows when running from that folder. On macOS the workflow also checks that the Mac app builds. It does not publish the app.

To build the Rust program from source, run the following commands in the repository.

```sh
cargo build --release --locked -p librarian-cli
./target/release/librarian gui
```

A source build carries no engines. For PDF and OCR support, run `librarian --library "/absolute/path/to/library" engines install` once and launch that trusted workspace with the same `--library` option. The terminal interface can install missing PDF and OCR engines on first use. In the Mac app, **Install engines** in Settings downloads them for a trusted profile. The browser interface never downloads engines. A source build renders Office pages with an installed LibreOffice or the `soffice` executable set in `processing.office_renderer`.

### Open the graphical interface

**Mac app.** Open `Librarian.app` on macOS 13 or later. It runs independently, uses private pipes to the Rust executable inside the app and opens no network listener. No workflow publishes the app. Build it on a Mac as described in [section 12.1](docs/RUST_FOUNDATION.md#121-build-the-mac-app), with a Rust executable from the same checkout and, for bundled engines, a trusted unpacked package for the same architecture. Each build is for the one architecture of the `--program` executable. A development build is ad hoc signed. `--candidate` builds a self-contained app with its own name, bundle identifier, default library, profile list, verified engines and Office, and runs engine and layout checks from the signed app. `--developer-id` signs a candidate with a Developer ID identity and the hardened runtime. Notarization is a separate publishing step. Keep the earlier installation. Use a new identifier for an independent preview and open copies for upgrade trials. Each app records its build in `Contents/Resources/provenance.json`. The packager refuses `ai.nampara.librarian`, the identifier of the production app.

**Browser or Cursive Portal.** Run `librarian gui` in a private interactive terminal. Open the exact `http://127.0.0.1:PORT/` address it prints as a page in your browser or a private Portal on that computer. Enter the eight digits in **Connect to Librarian** within five minutes. A code allows five attempts. A session ends after 30 minutes without a library request or eight hours after the code was issued. Refreshing or leaving the page needs a new code. The paired page can read files, write outputs and start jobs with your permissions. Keep the code and terminal private. Press Return in the terminal for a new code and to revoke the old page. Use **Disconnect** in **Library settings** to end the session. Press Ctrl+C in the terminal to stop sharing.

In a Cursive web Portal on macOS, **Esc** returns focus to the note. Use **Enter page** to return to Librarian. Choose **Close source** to resume keyboard navigation from the marked table cell.

### Trusted profiles

Provider work, installed workspace engines and settings belong to a trusted profile. Opening any other folder allows local work only.

| How the library was opened | Available work |
| --- | --- |
| Mac app: the profile offered at launch, a profile under **Profiles on this Mac**, or **New library…** | All work. **Library settings** offers **Change settings…**, **Diagnose…**, **Remember profile** and **Make default…** |
| Browser or Portal: `librarian --library FOLDER gui`, or the active profile confirmed at startup | All work with the saved settings of that folder. **Library settings** shows the settings and the terminal `setup` command. The page cannot change settings or manage profiles |
| Any other folder | Local extraction, PDF layout, reading, search, job inspection and export. Engines come from beside the executable, and an installed Tesseract can supply local OCR. No provider requests are made |

**New library…** creates a profile in an empty folder and remembers it on this Mac. **Make default…** changes the default for the Mac app and the terminal. **Forget** removes only the shortcut and its setup access. Files, credentials and queued work stay in place.

### Change settings in the Mac app

1. Open **Library settings** and select **Change settings…**. The draft lists Provider, API key, Models, Image reading, Processing, Limits, Connection check, Local engines and Diagnosis. Up and Down move between rows. Esc goes back one step.
2. Under **API key**, select **Enter key…**. A secure macOS sheet asks for the key. The key goes to the Rust process and is never shown in the window. Cancelling leaves the previous choice in place.
3. Under **Models**, select **List models**, choose the text and vision models and select **Use these models**. Listing contacts the selected server with the applicable credential.
4. Under **Connection check**, read the disclosure, check the request count and accept the charge before selecting **Send billed check**. A separate vision model can require two requests. A recorded check is reused while it covers the provider, server, protocol, key and models. Turning on image reading after a check that sent no image requires a new check.
5. Select **Review and save…**. For a new key choose **Store in the system credential store** or **Use for this session only**, then select **Save settings**. The key, the configuration and the verification record are written in one journaled step. An interrupted save leaves the earlier settings in force. Queued jobs keep their settings.

**Close** keeps the draft until you save, discard it, open another library or quit Librarian. **Continue setup…** in **Library settings** reopens it. **Discard…** and opening another library ask first. **Stop** ends a running setup task. A check request already sent can still be billed. **Install engines** downloads pinned engine files into the library. **Diagnose…** reads the saved configuration and the library's files and sends no network request.

### Make a searchable edition

1. Select **Choose a library…** and enter a folder. In a browser or Portal, check **Create a library here if needed** for a new workspace, and enter full paths on the computer running Librarian. The Mac app also supports file panels and a single dropped file or folder. The choice applies to this window.
2. Select **Import**, choose a source and an output folder, and leave **Extract locally** selected. Use **Options** to include subfolders. Select **Review files**, check the list and destination, then **Extract locally**. **Queue only** saves the jobs for later.
3. Follow progress in **Queue**. A graphical run processes only the reviewed jobs. Started batches continue after you close the app or stop sharing. Use **Pause** or **Cancel job** on each job you want to stop. A general terminal worker can process every queued job, including earlier AI work.
4. Open the edition in **Library** or search for a phrase. Select a passage or table cell to open **Source**. **Find a word or cell** locates another quotation or matching cell, and **See original** and **See cell** show the recorded evidence. **See cell** brings the chosen cell into view when its position is verified. Close **Source** to move from the marked cell with the arrow keys. In a long table, use **Show rows** to fill gaps around it. **Edition details** offers **Verify original** and **Published Markdown**. **Export** writes a separate copy.

Use **PDF layout** for a PDF's Markdown and layout JSON. This run stays with the host process. **Stop after this PDF** keeps completed files. See the [PDF reference](docs/PARSING_FOUNDATION.md) for the page and cell records.

For **Clean with AI**, open a trusted profile with a verified provider. In the Mac app, configure it with **Change settings…**. For a browser or Portal, first run terminal Setup in that workspace and launch with `librarian --library "/absolute/path/to/library" gui`. Review the provider, server address, content and per-job ceilings before authorizing either queueing or running AI work. [Section 2.3](docs/RUST_FOUNDATION.md#23-graphical-interface) covers pairing, profiles, saved jobs and limits.

### Graphical shortcuts

Use Command on the Mac and Ctrl in a browser. A browser or Portal may keep some shortcuts for itself.

| Key | Action |
| --- | --- |
| Command or Ctrl with O | Import |
| Command or Ctrl with Shift+O | Open a library |
| Command or Ctrl with F | Search |
| Command or Ctrl with 1, 2 or 3 | Library, Queue or PDF layout |
| Esc | Close a dialog, clear a search or close the source. In Settings, go back one step |
| Arrows, Home or End in a table | Move between displayed entries |
| Enter or Space on a cell | Inspect this position |

**Original cell** identifies one recorded position. A heading printed on multiple pages can have several contributing positions. If the reader can only find possible matches by text, choose one to inspect. Use **Back to text** after following a reference within the edition. [Search and source rules](docs/RUST_FOUNDATION.md#98-search)

## First use in the terminal

Run `librarian`. At the first start, **Guided start** and **Skip — go to Home** both ask for a workspace folder. The guided tour connects an AI provider, cleans a document you choose and shows the result. You can end the tour at any step and restart it with **g** on Home. Choose **Skip** to reach Home directly. Press **e** for local extraction into the searchable library or **a** for the Markdown and layout map of a document. Parsing needs no account, key or payment.

When AI work needs a provider, the terminal interface offers Setup. You can also press **f** on Home, or run `librarian --library "/absolute/path/to/library" setup` to visit every part in order. The quick path offers Cerebras. Verification sends a small built-in image or, for the fast pipeline with image reading off, a built-in sentence. The provider can charge for this check. Librarian reuses a recorded check while it covers the selected provider, endpoint, key, model and response format. Turning on image reading or leaving the fast pipeline after a text-only check requires a new check.

To parse one document from the command line, use this command.

```sh
librarian parse document.pdf -o results --create-output
```

`parse` reads PDF, Word, PowerPoint, Excel, OpenDocument, RTF, HTML, EPUB, mail, CSV, plain text and image files. For a folder it uses several worker processes. A file that stops a worker is tried again and then reported, and the other files are not affected. Running the same command again continues an interrupted folder.

With a source build, run `librarian engines install` once before the first PDF is parsed from the command line.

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
librarian --library "/absolute/path/to/library" gui
librarian --library "/absolute/path/to/library" setup
librarian status
librarian parse document.pdf -o results --create-output
librarian parse contract.docx -o results
librarian parse folder -o results --create-output --recursive
librarian parse folder -o results --recursive --jobs 8 --timeout 120
librarian parse folder -o results --recursive --replace
librarian parse scan.pdf -o results --ocr
librarian parse mixed.pdf -o mixed-results --create-output --ocr=selective
librarian parse poor-scan.pdf -o results --ocr=careful
librarian parse report.pdf -o results --structure
librarian parse filing.pdf -o results --structure=careful
librarian records results/filing.layout.json
librarian records results/filing.layout.json --expect-layout "$LAYOUT_BLAKE3" --source filing.pdf
librarian records --schema
librarian parse ledger.pdf -o results --words
librarian records results/ledger.layout.json --check-bands
librarian clean chapter.txt -o finished --create-output --extract-only --queue-only
librarian clean source-folder -o finished --create-output --recursive
librarian run
librarian show 12
librarian print 12
librarian changes 12
librarian search 'a phrase'
librarian search 'a phrase' --limit 100
librarian review 12
librarian --json review 12
librarian passage 12 0 --json
librarian passage 12 0 --find 17.5 --cell-image 0 --open-image
librarian passage 12 0 --cell 1,2,3 --cell-image 0
librarian export 12 -o other-folder --create-output
librarian export 12 -o other-folder --format txt
librarian export 12 -o other-folder --format okf --json
librarian budget 12 --max-requests 20000 --resume --start
librarian engines install
librarian engines install --structure
librarian engines install --careful
librarian doctor
librarian doctor --load-engines
librarian --help
```

On macOS, the parser samples free, speculative and inactive pages once at startup. [Apple’s vm_stat](https://github.com/apple-oss-distributions/system_cmds/blob/main/vm_stat/vm_stat.c#L132) reports the speculative cache separately. The estimate is capped at 70% of physical memory. If the required counters are unavailable, the coordinator budgets for one reader. This estimate cannot reserve memory against other applications.

For scanned tables, combine `--ocr=selective` with `--structure=all` to use local layout and table models. The slower `--structure=careful` additionally asks LightOnOCR 3 to propose cell positions on eligible table strips. It requires the structure and careful assets and a local llama-server on macOS or Linux. The extra reading is advisory. Candidate pages keep their initial table layouts and get whole-page review reasons for agreement, disagreement or lack of confirmation. In every mode, verify consequential figures and their row and column labels against the original page. A deterministic page can still contain a misplaced amount. When both careful modes share the vision server, the default is one worker. Use fresh output folders after changing engines.

For doubtful lines, `--ocr=careful` checks local vision proposals against the earlier word positions. Omitted words stay in place. Unsupported formula commands can cause a whole line to keep its earlier reading. Review critical values against the original.


**Table records.** `records` prints private JSON to standard output. Use the exact layout file from a completed parse. Set `LAYOUT_BLAKE3` to the trusted receipt's layout digest for the optional layout check. Pass `--source` to compare the original file with the digest declared in that layout. Each original table cell keeps its row and column even when two headings have the same name. The report proposes heading paths, sections, signed amounts and checks of printed totals. It can read footnoted years in stacked headings, associate repeated measures below periods and flag inferred closing parentheses in a separate column. Verify these suggestions against the source before using a figure. The command leaves the parse and source files alone. For a native PDF parsed with `--words`, add `--check-bands` to compare sparse ledger entries with the printed column lines and word positions. The portable API calls this operation `table_records`. See [the records format](docs/PARSING_FOUNDATION.md#34-table-records).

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

On ledgers with vertical rules and a header, the parser can use compact row labels to align alternating amounts across sparse columns. This needs at least four distinct label lines, multiple numeric columns with repeated entries and an aligned value for every label. Check the row, column and amount against the original, especially on wrapped entries and partial grids.

The bundled Paddle reader can check a previously confirmed script on later batches of a scan. It allows up to two unsuccessful script searches per raster during recognition. Mixed scripts, short lines and faint print still need review. When the reader has already recognized a continuous currency amount with two decimal places, the spacing pass can keep a narrow gap at its decimal or grouping separator together. Explicit spaces and wide gaps retain the usual handling. This rule does not correct digits or verify the amount.

Use `librarian parse scans.pdf --ocr=multilingual` to check uncertain readings with local script specialists. Install the bundled Paddle reader, Tesseract on PATH, its `osd` data and at least one supported language pack. The parser uses local files only. It can try up to two language packs on an uncertain upright region, so an additional pass can take several seconds. A script guess requires supporting text, word confidence and page coverage. The check rejects severe over-segmentation and loss of high-confidence ASCII digit sequences of at least three digits. A proposed word with three or more ASCII digits also needs a matching reading at that location. If the original confidently read a single Latin word in that box, Librarian keeps the word. Otherwise an unmatched number disqualifies the alternative reading. A failed check keeps the Paddle reading. Mixed languages, short labels and degraded pages still need review. The option is command-line only. Use a new output directory whenever the installed engines or packs change.

On pages with two suspect legacy typefaces, multilingual mode can also check each typeface against the printed script. If two different scripts are detected, the reader checks both together. Only unambiguous word positions with strong support across the typeface qualify. This repair skips words containing numbers and keeps the original readings in the layout as excluded evidence. Missing packs or weak evidence can leave garbled text. Check these pages against the original.

On noisy searchable scans, selective and multilingual OCR can verify hidden text with isolated fragments, broken brackets or unexpected capitals within several words. The reader weighs confidence both by character count and by word on well-aligned pages. It keeps ambiguous numeric conflicts for review. When adjacent OCR fragments on one line exactly reproduce a numeric source token inside its original box, the source stays intact and the fragments point back to it. The layout pass checks titles against other panels, numbered sections, list runs and ruled columns before applying author bookmarks.

The parser retains OCR weight and slant estimates on words. Table cell text omits those estimates. Native font styling, links, underlining, highlights and strikeouts remain available. For searchable scans and pages read entirely by OCR, the parser can recover groups of horizontal rules from the page image if vector rules are absent. It requires a header and repeated gaps between columns on numeric rows.

Selective OCR can read a noisy hidden transcript again on a page with one large image region. Unexpected characters inside words or a high share of isolated fragments can trigger the check, including on sparse scans. The second reading must have sufficient confidence, character coverage and spatial agreement. Exact matches contribute to confidence and reuse their original slots. A numeric source token survives a weak conflicting reading or a proposed merge. The word map links each displaced word to its surviving counterpart. Unmatched source words stay in the text. A rejected reading retains the transcript. Review the source image before relying on disputed text. The bundled OCR reader resets its script preference at each raster. It can reuse that preference within the same raster.

The table reader checks repeated column groups, aligned amount columns, parallel panels and drawn or shaded grids. The heading reader uses spacing and adjacent text as evidence for stacked labels and section breaks.

**Export this edition** in the document menu writes the same three formats as `export`. Markdown uses the current presentation settings. Plain text reads the accepted body, labels table values, and includes linked notes at first reference. An Open Knowledge Format (OKF) v0.1 directory contains a linked index, a concept with edition metadata and the images it references. Repeating the same export reuses the matching result. Export uses the existing job and makes no model requests.

Library publication checks each distinct referenced image and installs images before the document. On macOS it stages up to 16 images at once on the destination volume. It syncs each temporary file and requests a drive flush before installing a batch. Publication preserves conflicting files. A stopped export may leave unreferenced images. On retry, identical images can be reused. If a file is incomplete or differs, use another output folder or preserve and move that file aside. A hard stop can leave hidden temporary files starting with `.librarian-image-` or `.librarian-document-`. The next run leaves those private files alone. After installing the last batch, the writer rechecks the linked files. Keep the output folder private while exporting. Changes to the folder and its files can still race publication. Repeating an OKF export compares the existing bundle with the edition and its images before making another set of image copies.

Markdown and OKF export copy only figures and linked images retained for that edition. The writer resolves references across the assembled Markdown. A source Markdown file with image URLs under `assets/` keeps those URLs and gets a review note on new import. Supply the linked files separately. A matching filename in another job does not authorize a copy. The writer also checks image evidence kept for passages that could not be resolved. When importing a saved web page, keep the supporting pictures beside the page or in a companion folder outside any Librarian workspace.

Use `librarian review JOB` for a finished library job. In the terminal, choose **Review notes** on the document menu or result screen for a job marked **Needs review**. The list puts specific findings first. General OCR reminders share one line per reading method. A block can contain both kinds of OCR or have additional findings. Only blocks without a specific finding count toward the general-only total. The list leaves the job status and saved findings intact. `clean --body-only` and `output.review_notes = false` omit the list from Markdown. Both keep the record in the library.

`librarian --json review JOB` returns `librarian-review-v1` with block counts, a summary and ordered entries for flagged blocks. Each entry has a one-based `number` for the list, the zero-based `block` for `librarian passage JOB BLOCK`, source `pages` when known and every original message with its category. A finding has a page only when the stored layout confirms that specific notice. For other messages, consult the entry’s pages and the original wording. The CLI opens the database read-only. This command is separate from `studio review`.

The library reads saved paragraphs in Word content controls in order. It uses stored field results and skips field instructions, deleted text and move sources within those controls. It does not update fields or reproduce the original layout. The review list groups matching consecutive content-control notices. Reimport the original to use the revised Word reader.

Search reports the job and zero-based block for each hit. An entry includes its title and passage. All terms must occur in the entry. Enclose the whole query in straight double quotes for a token phrase. The reader checks a consecutive string. A search candidate for `17` can contain `17.50`, but the reader only marks a separate `17`. `search` returns 20 hits unless `--limit` sets another number. In the terminal, press Enter on a hit to read the passage, **s** for its source, **f** to locate another quotation or value in the passage and **o** to open the retained original. On the source screen, **i** opens a recorded page, region or matching table cell. On the command line, `passage JOB BLOCK --source-image N` produces the image of source N. `--find TEXT` looks for literal text in the source excerpts and table cells. `--cell LINE,ROW,COLUMN` selects one table cell by the first table line within the block, the display row and the cell in that row, each counted from one. `--cell-image N` produces an image of matching cell N and needs `--find` or `--cell`. Add `--open-image` to view the image, or use `--open-original` to open the complete original. A passage with no recorded source coordinates gives the retained file path. Before opening a retained original, Librarian checks its BLAKE3 digest. If the recorded copy is damaged, re-importing the intact source keeps the damaged file and supplies a verified replacement for earlier editions.

`doctor` prints the configuration in use, the pinned engine assets and the Office renderer found, and makes no provider request. `doctor --load-engines` also loads PDFium and the OCR models.

The complete list is in section 6 of the [Librarian reference](docs/RUST_FOUNDATION.md).

## Properties

- A source file is never modified. When a job first runs, a copy of its source is stored in the workspace.
- Use one writer in each parse folder. In the CLI, Ctrl+C lets active files finish and returns status 1. Restart the same command to reuse verified results or complete a missing companion file. Changes to the parser, engines or settings can require a fresh pass. Readings that depend on system Tesseract run again. `parse` can upgrade a limited pair when a complete retry matches its source and settings. Each member must still match the recorded output or the new reading. Other conflicts require a new destination or an explicit `parse --replace`. Originals retained on external drives are checked by digest before reuse.
- Terminal Setup and Settings in the Mac app can save a key in the system credential store or keep it in the current process. A session key can be passed to a worker started by that session. A separate launch does not inherit the session. In the Mac app it lasts until the app quits, and queued jobs need it entered again after a restart. Keys stay out of ordinary configuration, job records, logs and command-line arguments. The browser page and the window's interface code never receive a key.
- Work is recorded in a local database as it is done. An interrupted job resumes from its last checkpoint.
- A job keeps the configuration it was queued with. Saving Setup or Settings does not alter queued jobs.
- Request, token and cost ceilings apply to each job. A job that reaches a ceiling stops and keeps its work. Its ceiling can then be raised, with explicit authorization, and the job continues from its checkpoint. What was used is not reset, and each change is recorded.

## Limits

- The Parse form and `parse` read the formats listed in section 2 of the [parsing reference](docs/PARSING_FOUNDATION.md). **PDF layout** in the graphical interface accepts PDF files only. In a PDF the parser reads raster regions on scanned and mixed pages on request, with `parse --ocr`, with **Local OCR** on the Parse form, and in the fast pipeline of Clean when `processing.ocr` is `paddle` or `tesseract`. The reading is done by a local OCR engine, which must be installed: the bundled engine, or Tesseract. The route names unread regions. Fast local extraction of JPEG and PNG uses the same engine selection and keeps the original image bytes, positioned words and table cells.
- The fast pipeline includes PDF illustrations as local images. Its copyeditor reads the reconstructed text. Use the editorial pipeline with image reading enabled when the words in scanned diagrams need to be described in the text. Of the office formats it reads only `docx`. The editorial pipeline reads the others.
- A section of the fast pipeline that its checks do not confirm is published as the last round left it, and the document is marked for review.
- The editorial and archival pipelines do not use the parser.
- A status of `complete` records that processing reached its end. It does not state that the published text is correct.
- Settings can be changed only in the Mac app, for a trusted profile, or with terminal Setup. A browser or Portal page shows them read-only. The Mac app keeps its settings draft in memory, and quitting the app drops it.
- The Mac app is built locally for one architecture. It is not notarized.
- Section 9.9 of the [Librarian reference](docs/RUST_FOUNDATION.md) records paid editing trials on damaged public-domain text and a short spoken example. The [parsing reference](docs/PARSING_FOUNDATION.md) records an independent cell-by-cell check of a published USDA report. Those trials do not cover the new graphical interface with personal documents.

For a dictated transcript saved as ordinary text, use `librarian clean talk.txt --transcript -o editions --create-output`. SRT and WebVTT files already identify themselves as speech. General documents keep the standard copyedit.

## Checking a change

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
```

Measure parser changes as described in section 8 of the [parsing reference](docs/PARSING_FOUNDATION.md). Section 7.1 gives the command for comparing Librarian, a local OpenDataLoader CLI and saved Markdown on the same PDFs with one evaluator. Use a new or empty directory outside the input trees for each run. Check `report.json` for the document counts behind each score.
