# PDF Studio for offline operators and editor integrations

The [Mac workbench](STUDIO_MAC.md) uses these projects and commands. Finish editing in one window before changing the same revision from a terminal.

Use `rip` to copy a local PDF into a project outside the library queue. Open the project with `studio desk`, compare the extracted blocks with the PDF and export a new edition. Keep the whole project for source checks, corrections and undo. Editing an exported Markdown file creates no history event.

For a disconnected installation, see [the offline operator guide](STUDIO_OFFLINE.md). A visual editor can hold a verified working copy open with [the local JSONL session](STUDIO_SESSION.md).

## Choose the executable

| Installation | How to start | Engine location |
| --- | --- | --- |
| Restricted Studio | The Cargo binary is `librarian-studio`. `tools/package_studio.py` installs it in the staged directory as `librarian`. Run `./librarian` with terminal input and output to open the desk. Its public commands are `rip` and `studio`. | The executable directory is the root. Studio opens no library or runtime profile. Keep `engines/pdfium` and the sibling helpers in place. |
| Existing full Librarian CLI | Press `v` on terminal Home or run `./librarian studio desk`. The same `rip` and `studio` commands are available. | The full CLI resolves its data root before dispatching these commands. Run `studio doctor` with the executable and root you intend to use. |

Run the examples from the chosen executable directory on macOS. Substitute `./librarian-studio` when using the unrenamed binary. Keep the two installations separate. Use private local storage for projects, temporary files, drafts, reports and editions. Choose unused output names. Shell redirection can overwrite reports.

### Check an offline installation

For a staged Apple silicon Mac runtime, authenticate the inventory against a trusted copy before checking the files. Stop on a mismatch. `build.json` records the target, executable, Vision worker, PDFium and any bundled structure or inference assets. `SHA256SUMS` covers the staged files. The default signing identity is ad hoc.

```sh
shasum -a 256 -c SHA256SUMS
./librarian --help
./librarian studio doctor
```

`doctor` loads PDFium and reports `engines_path`, `pdfium`, `ocr`, `structure`, `ranker` and `llama_server`. Exit status 0 means `rip_ready` is true. Status 1 can accompany a PDFium failure. `structure.installed` reports whether the required files passed inspection. `structure.loadable` stays `null`. Doctor runs no OCR or inference. Check the paths and try a representative document.

For offline staging, `tools/package_studio.py --binary PATH --pdfium DIR --output NEWDIR` takes a compiled restricted binary and an installed PDFium directory with its manifest and notices. It requires native arm64 macOS, Python 3.11 or later, local build tools and a populated Cargo cache. It builds `librarian-vision`. Optional `--identity ID` selects a signer. Optional `--inference DIR` takes the static arm64 bundle from `tools/build_mac_inference.py --source CHECKOUT --build NEWDIR --output BUNDLE`. The builder pins the llama.cpp checkout and options. For a rank-only package, pass `--rank-only` with `--inference DIR` and a CLI built with the `rank-only` feature. Supply GGUF weights separately. Both Studio packagers accept `--structure-engines PATH` to include ONNX Runtime and the layout and table models.

## Import without network access

Raw import uses PDFium on the project copy. It requires no account, provider, network service or language model. Install the engine before disconnecting or pass `rip --pdfium PATH` to a trusted local dynamic library for that import. Later rendering uses the installed engine.

```sh
umask 077
pdf="$HOME/Documents/Source.pdf"
work="$(mktemp -d "$HOME/PDF-Studio.XXXXXXXX")"
p="$work/draft.librarian"
./librarian --json rip "$pdf" --output "$p" --ocr off --progress > "$work/import.json"
./librarian studio inspect "$p"
./librarian studio inspect "$p" --page 1 --words > "$work/page.json"
./librarian studio findings "$p" --page 1
./librarian studio preview "$p" --page 1 --output "$work/page.png"
open -a Preview "$work/page.png"
```

For one PDF, omitting `--output` replaces the filename extension with `.librarian` beside the input. `--ocr off` is the default. It retains the PDF text layer, including embedded OCR. A scan may appear only as a picture. `--ocr missing` reads raster placements without adequate words. `--ocr all` also reads placements with text and can produce competing readings. These modes operate on raster regions. They give no guarantee of a new transcription of each page.

Choose a local reader with `--reader` when OCR is enabled. On macOS, `vision` uses the sibling Apple Vision worker with language correction. `vision-fast` uses its fast mode without language correction. In restricted Studio on macOS, `auto` requires the sibling Vision worker. A missing worker stops recognition. Restricted Studio disables Tesseract. The full CLI can also use `paddle` with installed assets or `tesseract` with English data. Use `studio doctor` to inspect the actual `auto_order` and installation before selecting a reader.

```sh
./librarian rip "$pdf" --ocr missing --reader vision --output "$work/scan.librarian"
./librarian --json rip "$HOME/Documents/Intake" --recursive --output "$work/projects" > "$work/batch.json"
```

Folder import requires `--output` for the destination parent. It processes sorted PDFs one at a time and preserves relative paths. `--recursive` descends into nonhidden subfolders. Discovery skips links and recognized project directories. Before importing each queued PDF, Studio checks that it is still a regular file and compares its size and modification time with the discovery record. On Unix it also checks the device, inode and status change time. A mismatch fails that item. Keep inputs stable during copying. The discovery check does not compare file contents. Existing or conflicting names can fail individual imports. A completed batch with failures returns status 1 and keeps successful projects. Read both `completed` and `failed`.

Folder JSON adds ordered `outcomes`. Each item gives `source`, `target` and `status`. The zero-based `index` selects the corresponding entry in `completed` for `completed` status, or in `failed` for `failed` and `existing_unverified`. The last status means an occupied or conflicting name. No earlier output was verified or overwritten. `cancelled` and `not_started` have no index. A cancelled discovery reports only confirmed jobs.

The `stop_reason` is null on a normal return. Interrupts produce `discovery_interrupted` or `cancelled` and status 130. A progress write failure stops the batch with `progress_failed` and status 1. A single success retains its report. A stopped single import also uses the batch envelope. A validation error may exit before any report.

For automation, pass paths as separate arguments and capture stdout, stderr and exit status independently. Global `--json` replaces the `rip` summary with one JSON value. A single import reports the project, revision fields, counts, local OCR pages, reader and timings. Noninteractive `studio` commands already emit JSON. `studio session PROJECT [--edition DIR]` reads one request and writes one reply per line. Send only complete newline-terminated messages. `desk` and `review` stay interactive with `--json`. `--progress` on `rip`, `studio reread`, `studio check-held`, `studio clean` and `studio export` writes JSON lines to stderr. Allow other diagnostics there. Drain both pipes concurrently. Check the final result and output before continuing.

For Clean and Export, `phase` identifies the operation. The `done`, `total` and `cached` fields count choices. They are zero for plain Export and for the initial source check before a service or reread. Ignore any unfamiliar progress fields. Some records include a `step`.

| Step | Meaning |
| --- | --- |
| `check_paint`, `check_ink` | `page` is the current PDF page out of `pages`. Pages can be skipped. The checks look for covered native text and compare OCR to the printed page. |
| `checking_model` | Preparing the local model identity for the decision cache. |
| `images` | Preparing candidate `region` out of `regions`. Some regions yield no image. |
| `saving` | Preparing the final commit. Wait for the result before using the edition. |

On Unix, Studio can stop a `studio` job when its progress pipe stays full for ten seconds. With `--job-errors`, a stalled or broken progress pipe produces `progress_failed` on stdout. Closing the watched host pipe requests cancellation. Import keeps its own interrupt handling.

The Mac client requests a revision-bound plan before a selected OCR job. It shows protected pages and requires an explicit selection for replacement scans. The Focused plan also tells Clean with AI when to offer existing readings by default. See [the Mac guide](STUDIO_MAC.md) for the selection limits, system check and stop behavior.

The saved `review.json` includes the same `coverage` counts as the clean report. For a complete score or two valid votes, `decisions[].cached` is true when Studio reused that comparison and false when it ran during cleanup. Manual choices, human marks, skipped comparisons and invalid or partial answers omit this field. The request count can exceed the number of comparisons because each complete chat decision requires two votes.

An attached plan exposes the same boolean in `origins[].cached` when the row labels agree with the recorded comparison counts and the call count is sufficient. Missing cache details, including those in older editions, leave the source of reuse unspecified. The label describes that cleanup run. Reopening the plan runs no model. Keep the original decision, the human mark and any held preference distinct.

To check a small set of held preferences, use the original project and its clean edition. The first command shows the selected PDF pages without starting OCR. The second uses a local reader and emits one JSON object. Only progress goes to stderr.

```sh
./librarian studio check-held "$p" --edition "$work/proof" --plan-only
./librarian studio check-held "$p" --edition "$work/proof" --progress
```

The `librarian.held.v1` report carries the revision, plan ID and mark revision. Pin the displayed `--plan-id` and `--mark-revision` together when requesting a check. Refresh after a conflict. The `questions` keys are the one-based numbers on this full review sheet. Keep and Later marks remove those questions from the open holds. Other suggestions and questions stay outside this check.

| Status | What happened |
| --- | --- |
| `planned` | A single live embedded word can be checked. Only present with `--plan-only`. |
| `protected` | The project or scan flagged possible sensitive text, or the annotation check was unavailable or incomplete. No comparison is shown. |
| `not_comparable` | The question lacks a single corresponding live embedded source word. |
| `no_text` | The page scan yielded no usable words. |
| `no_distinct_match` | No qualifying difference. `reason` distinguishes `matches_current` (a reciprocal, conflict-free match with `original` and `optical` slots), `ambiguous` (including conflicting alternates or failed reciprocity) and `unlocated` (unusable source position or missing OCR word). Older reports can omit `reason`. Treat those as unresolved. |
| `difference` | A reciprocal word match differs from the original. `matches_alternative` distinguishes the proposed word from a third reading. |

In a plan, `pages` lists the selected pages. In a completed run, it lists the pages scanned. The reader is null if there was no OCR. Each page is read once, with no project cache or separate output. A difference carries zero-based original and temporary scan slots. The temporary slot cannot address the project. Add `--include-reading` to retain the private `reading.text` and `reading.bbox` on each difference, including a third reading. The box uses displayed PDF page coordinates. Treat the result as sensitive. No status guarantees that covered material was detected. The same OCR engine can repeat an earlier mistake. Inspect the word in the source before accepting anything. This command never marks, selects, edits or publishes. The separate `--against` workflow still requires a full optical project.

In an index, check the number beside the entry and the punctuation around it. A second reading can suggest a digit in a range or a comma-separated list. Use the printed page to decide. A nearby page number alone is insufficient evidence. Keep and Later stay in effect when a previously uncertain match confirms the exact same index choice. A different number needs fresh review.

Pass `--json --job-errors` before a single PDF `rip` or `studio doctor`, `image`, `reread`, `check-held`, `clean`, `verify` or `export` to request a short failure code. The flag leaves normal results unchanged.

For example, `librarian --json --job-errors studio reread "$p" --revision "$rev" --plan-only` can return the following response with a nonzero exit status if another editor has changed the project.

```json
{"schema":"librarian.failure.v1","ok":false,"error_code":"stale"}
```

Show a local message keyed by the code. The failure object contains no path, source text or diagnostic. Protect ordinary results and stderr separately. Argument errors, a broken result pipe or a terminated process can leave no usable response. `doctor` retains its inventory and returns status 1 when `rip_ready` is false. A stopped single import with the flag returns the short failure object in place of the batch report.

| Code | Action |
| --- | --- |
| `stale`, `marks_changed`, `inspections_changed` | Reload and review the current version |
| `busy` | Wait for the other operation to finish |
| `not_durable` | A write became visible. Check the saved copy before retrying |
| `destination`, `storage_full`, `read_only`, `permission`, `missing_file`, `memory` | Check the selected files, destination, access and available resources |
| `model_file`, `model_runtime`, `model_service`, `invalid_replies` | Check the local model, runtime or service and inspect the result before retrying |
| `unsupported_reading` | Check the project and reader version |
| `unsupported_job` | Use ordinary JSON for folders and other commands |
| `cover_budget` | The inspection limit was reached. Check the one-based `page` privately before sharing the original |
| `refinement_check`, `protected_continuation` | Inspect `page` in the original. Reimport before refining an uncertain page or select pages away from the protected join |
| `cancelled`, `progress_failed` | Check the destination before retrying. An interrupted import returns 130. A failed progress write returns 1 |
| `failed` or unknown | Treat the job as failed and check the output |

For a client that already displays a project, pass `--revision REV` to `studio image`, `studio reread`, `studio clean` or `studio export`. Read the opaque revision from `studio inspect`. For `studio clean`, pass `--mark-revision ID` from the review plan as well to require the displayed marks. A mismatch at open fails before the job runs. This check does not lock the project for the duration of the job. Use the returned source and revision to label the result. Reload if the working copy has moved on.

## Inspect original form fields

~~~sh
./librarian studio forms-schema > "$work/form-schema.json"
./librarian studio forms "$p" > "$work/fields.json"
./librarian studio forms "$p" --page 1 --revision "$revision" --captions > "$work/captions.json"
./librarian studio forms "$p" --page 1 --revision "$revision" --include-values > "$work/private-fields.json"
~~~

For the last command set `revision` to the current `version.revision` from `studio inspect`. The revision check is optional. A mismatch aborts. Use the PDF page number starting at 1. Store the output in a private directory. It may contain sensitive text. The value report reads the original PDF even after edits to the reading copy.

The JSON report `librarian.forms.v1` binds the inventory to the original source digest, base map and revision. A widget's address is its PDF page and zero-based annotation index. Link annotations count toward the index. Rectangles use top-left display coordinates in points. A missing rectangle has no trustworthy location. A widget is one occurrence. Several widgets can share a field.

**Printed captions.** `studio forms PROJECT --page N --captions` adds tentative links between original text or choice controls and isolated printed labels. `caption_hint.word_indices` refers to zero-based words in that page of the original `blocks.json` input, bound to `base_blake3`. `placement` describes the label relative to the control. `caption_status` reports whether the page was inspected. An inspected page may yield no links. A split label or a nearby checkbox or radio option can make a link ambiguous. Crowded, covered or unsupported material can also prevent a link. The report never adds fields to ordinary tables or edits printed text. Stored values still require a separate `--include-values` flag. Check each link against the original page.

Check `status`, `source_coverage`, `stored_coverage`, `omitted_widgets` and each widget's `disposition`. A complete inventory can still have unavailable values. `reported_widgets` counts rows returned, including widgets with no value. The command limits a document request to 4,096 pages, 131,072 annotation slots and 16,384 widgets. A page survey stops at 16,384 annotation slots or 2,048 stored overlays. Request one page at a time when a document limit applies. Per-page limits still apply. Unreadable slots and incomplete surveys can conceal additional widgets.

By default the command omits the `value` key. `--include-values` requires one `--page`. It allows eligible stored text and choice values and individual button appearance states. `off` and `non_off` refer to PDF state names. A missing appearance state remains unknown. Group values and export names stay private because multiple widgets may share them. The report does not include field names, scripts, notes, signature contents or attachments. It withholds password and no-export fields. It also withholds values on pages with redaction findings, incomplete surveys or uncertain text visibility. Overlaps, off-page positions, XFA and other unsupported cases may prevent inspection. The text budget is 4,096 UTF-8 bytes per field and 65,536 bytes per request.

Treat `stored_unverified` as a value to check against the source image. The report cannot prove visibility, authenticity, signature validity or successful redaction. The command leaves the project and reading copy alone. It does not fill, submit or rewrite a PDF.

## Work at the desk

```sh
./librarian studio desk "$p"
```

Omit the project to open a project folder, import one PDF or import a folder. Move with Up/Down or Tab/Shift+Tab. Enter or Space activates a menu choice. In the browser, Enter opens a folder or selects a file. Space selects the folder. Esc goes back. Typed paths need the full path without shell expansion. Choose recognition, the reader when needed and the destination. For a batch, choose whether to include subfolders and open a saved project from the results.

For Studio confirmations with **N reset**, use the arrows and Enter. The first choice makes no change. N restores that choice. Space and typing cannot select an action. If the warning spans several screens, use PgDn to review it to the end before confirming. A resize resets the selection. Esc goes back.

| Project action | Controls and result |
| --- | --- |
| Inspect and edit blocks | Left/Right changes page. `s` opens the section list. `f` opens findings. `g` goes to a page. Up/Down or Tab/Shift+Tab moves by block. Page Up/Down jumps through the list. Home/End goes to either end. `/` and `?` search forward and backward. `n` and `N` repeat. `p` saves a page PNG. |
| Block actions | Enter or Space opens the selected block. Read it, correct text or a cell, change structure, move, resize, reorder or remove it. Picture actions include alternative text, source crop and PNG replacement. Save a block preview to compare with the source. |
| Change several text roles | Press `m` to mark or unmark a body paragraph or heading. Marks persist as you navigate pages. Press `b` or Enter to choose a role. Review the block IDs and excerpts before applying. Esc backs out of the prompt or clears marks in the block list. Changing a role clears its paragraph join. One undo restores the set. Marks are local to the open revision and clear on reload. |
| Text editing | Enter inserts a line break. Ctrl+E or F2 submits the edit. Esc asks before dropping changed or recovered text. Ctrl+D or F3 saves a separate UTF-8 copy outside the project. Saving a recovery copy closes recovery. Pasting checks for NULs and the 1 MiB UTF-8 limit. Ctrl+S with changed text offers to save a draft copy and exit. Only a successful project edit enters history. Use `u` and `r` in the block list to undo and redo. |
| Check a saved edition | Select the edition folder. Check its inventory and project revision and replay its proposed changes. Compare the displayed receipt digest with a separate record. |
| Inspect findings | Choose a reason, then a location. The reason counts findings. A location shows the count for that check. A visible block opens by ID. **Page only** opens the page at the first visible block, if any, for a page check or a hidden block without a unique target. OCR conflicts can span locations. Each disputed word counts once at the visible block for its linked source word or at page level if ownership is unclear. Press `p` to save a page PNG. Esc from locations returns to reasons. Opening a finding leaves review marks unchanged. A page can contain transcription errors with no structural findings. |
| Reread locally | Choose a mode, a reader if needed and a new sibling folder. Review the plan before confirming. On completion, continue to open the child. Back leaves the saved child on disk and keeps the original project open. |
| Review OCR choices | Compare alternatives and save marks or apply a selection. Use **Review a saved AI edition** to load decisions from its edition folder. |
| Clean with AI | Choose a local GGUF file for bundled likelihood scoring. Builds with chat support also offer a selected ranker, `llama-server` or a local service. Select weights or service settings and an unused edition folder. Select a cache policy when offered. For a service with a bearer token the desk skips the decision cache and this prompt. Check the target before choosing **Run or resume**. |
| Export current revision | Choose reading copy or transcript, with images or text only. Select a new folder. Check the parent path above the new folder name. The desk uses the revision shown when you chose Export. If the revision changes before publication, reopen the project and review the changes before exporting again. Close the project to leave it. |

When Studio finds image regions still awaiting OCR, the desk shows a page count. **Clean with AI** and text-only exports pause before proceeding. Return to the project to **Reread locally**, or deliberately continue with a working copy. Model comparison can only rank readings already present.

## Keep the source and history together

| Project member | Contents |
| --- | --- |
| `source.pdf` | Copied PDF used for previews, rereading and source crops. |
| `raw.md` | Initial transcript for this project's extraction, with page markers, running matter and picture links back to `source.pdf`. Later edits leave it unchanged. |
| `blocks.json` | Source identity, input format, pages, words, geometry, fonts, outline, routing, coverage, statistics, findings and initial blocks. |
| `blocks.schema.json`, `patch.schema.json` | Schemas saved at project creation. Later workers can support additional operations. |
| `history.json` | Map identity and ordered apply, undo and redo events. Opening the project replays active changes. |
| `assets/` | Imported PNGs stored by digest. Retain images required by earlier transactions. |
| `marks.json` | Saved human bookmarks with an independent revision. |
| `reread.json` | Plan and results of a local reread, when present. |
| `observations/`, `.marker-cache/`, `decisions/` | Optional reusable OCR results, marker samples and model choices. Protect them as document material. |

`inspect` returns `source` with `name`, `bytes` and `blake3`, plus `version`, `pages`, `stats`, block and finding counts and `damaged_images`. Coverage distinguishes native, embedded OCR, locally recognized and excluded words. Extraction statistics and findings describe the underlying reading. Use `inspect --page N` for current blocks including removed and evidence blocks. `--words` requires `--page` and adds the source word array. Page output includes `source_boxes` keyed by the original block IDs. Compare these rectangles with the current `bbox` after moving, cropping or removing an element. Inserted blocks have no entry. The [session guide](STUDIO_SESSION.md#page-and-evidence) describes the coordinates.

When writing a reading edition, Studio protects leading punctuation that could start a Markdown list. A style change in the middle of a line no longer makes a following page reference such as `62.` look like the start of a numbered list to the writer.

Pages start at 1. Word, font and cell references start at 0. Array order gives reading order. Rectangles use `x`, `y`, `w`, `h` in points from the displayed top left. Page inspection includes dimensions, optional `pdf_to_view` and routing. Keep the page and block ID with each selection. Word references point to source evidence even after text or placement edits.

`studio preview` renders the source page. `--block ID` shows an imported image or crops a source picture using its crop or box. For text and tables the original words determine the source region, even after a move. Where the region cannot be located, a full-page PNG and `whole_page_fallback` flag identify the fallback. `--width` accepts 100 through 4096 pixels and defaults to 1300. Use actual PNG dimensions for overlays. Previews cannot show reflowed edits.

### Check reading order and artwork

On pages with parallel columns, follow the block array through the first full-width heading or figure. Studio uses column alignment and the space around these breaks to group nearby paragraphs, notes and captions. It can combine a chapter number with its heading, restore a large opening letter to a paragraph and recognize a repeated column of drawn bullet marks. Inspect the source words if the title wraps, text runs into an adjacent column or a dot may be part of the illustration.

In a scanned book a printed contents page can help resolve heading levels. Studio checks that several distinct page numbers agree on the offset between printed numbers and PDF pages. Changing an existing heading also takes a full title match, including punctuation, at the expected page and an unambiguous indentation level anchored to a division such as a chapter. On a continuation without a division label, the full pattern of inner tabs must also align with those on a page with a printed division two PDF pages earlier. Equally spaced tabs on an unlabelled continuation, a change of division type or competing offsets can leave the existing depth in place. Top-level, numbered, edited and declared headings retain their levels.

When a reference is missing or looks like `6l`, use a focused reread on the affected pages. For example, `studio reread "$p" --pages 5,7,11 --plan-only` shows the work before loading a reader. Run again with `--output` in place of `--plan-only` and review the new project. A number recovered next to the title or over damaged digits needs your approval. Compare the printed number with the crop before accepting. Studio can also join a wrapped figure title to the line that carries its page number.

In a scanned table of contents, a page number that jumps backwards can prompt a focused reread. The two neighboring entries and matching headings must locate a unique destination. Studio checks the last printed number and its adjacent label in the scan. A matching optical reading can offer a missing digit or a page number split into two pieces for manual review. The predicted destination alone supplies no text. The check uses only remaining crop capacity and leaves the rest of that line untouched.

On contents and illustration lists, letters and numbers establish the row height even when OCR has boxed every dot individually. Reading Markdown can shorten long dotted leaders to a single ellipsis. An ellipsis without a number still means that the locator is missing. Check the scan before adding one. The transcript and block map keep the original punctuation.

A table may have lines around its headings and only white backgrounds behind the records. Studio uses those cell boundaries to keep a wrapped label with the values on its final line. A blank header cell can survive above a column label when the PDF paints the two cells separately. When only the headings have borders, Studio can still pair them with a complete aligned set of numeric rows. Check row labels and column groups in each page block. A printed dash stays a dash.

Some statistical reports place the table title, the figures and a source note inside a single outer frame. When repeated values and the column headings line up, Studio keeps the title and note outside the editable table. Short rules identify shared units. Review printed footnote numbers against the page, especially where the text shows a raised digit inline.

Studio can show a measured reference such as an elevated 2 in both a pipe table and a table with merged headings. The JSON and cell editor still contain ordinary digits. Saving a cell as written also records your choice to use literal text. Undo the edit to restore the source projection. Opening an earlier project leaves the original transcript intact. Export it again to use any saved superscript measurements.

When a printed table omits part of a dividing line, Studio checks the figures against the column headings. An empty period stays empty. You can edit the resulting cells individually and compare them with the page.

Check a sparse row against the headings immediately above its panel. Studio leaves gaps in place when the printed row omits the first period, the last period or an intermediate value.

Check that the final page of a table carries the full set of headings. Studio can use the printed headings and values to recover a short continuation even if only two rows remain. A cell containing `x` keeps its source marker.

In a repeated phrase, check both the word and its punctuation against the PDF. Studio can ask OCR to look again even when the last word of a paragraph sits by itself. A second occurrence guides the crop and has no vote on the suggested spelling. The normal review and alignment checks apply. On these extra crops the neighboring words supply visual context only. A split word, a reading over two source slots or an unfamiliar spelling cannot enter the review from that crop.

If Studio reports a reading obscured by a later fill, inspect the source page and import the original PDF into a new project. The internal copy option cannot override that finding on the old reading. The local PDFium engine must be available even for text-only output containing native readings. Keep the old project if you need its edit history. Check any earlier Markdown, decision files and shared copies separately. The source PDF and evidence in a project retain original content, including hidden words. Studio cannot certify a redaction.

The public comparison records publication refusals. See [Studio on DP-Bench](STUDIO_BENCHMARK.md) for the separate working-copy experiment and its limits. Keep private material out of the benchmark directories.

During export, Studio checks source readings before writing the edition. Add `--progress` to follow the checks on stderr. Only the final successful response and receipt confirm publication.

If the first word on a scanned line begins with an unmatched opening bracket near the binding, Studio may offer a reading without that bracket. Compare it to the scan. A citation or a quotation can continue on another line. Keep the original when the mark belongs there.

A regular set of horizontal bars, an axis and aligned labels can look like a two-column table. Where the geometry agrees, Studio keeps a picture of the plot and separate editable labels. It retains the original grid in the evidence layer. It does not calculate values from bar lengths. Check both the picture and labels before relying on a figure. Ambiguous layouts can remain separate blocks or a table.

A vertical column chart can look like a table full of empty cells. Studio checks the printed scale, numeric labels and the column shapes together. When they agree, select the picture to see the whole panel. The text edition lists scale ticks first, then the printed values in groups from left to right. Within a stack, read from top to bottom. Category and legend text follows. Studio joins wrapped categories only when their position and the original word order agree. Check the picture for which series belongs to each colour. Studio keeps the original table and other source blocks as evidence. It does not infer missing numbers from heights.

### Check a table cell

**Printed table headings.** The reader checks where the printed dividers start and stop. A section label can span a closed band. A range can span smaller fields when both printed endpoints and the surrounding rows agree. A gap before a unit can stay inside a centered value. Inspect the PDF before using the inferred cells. The original word positions remain available.

**Trace a saved cell.** Use `librarian studio trace-cell PROJECT --revision REV --page PAGE --block ID --row R --col C` to inspect a single table in a Studio project. Read `REV` from `version.revision` and `ID` from the table block in `studio inspect`. Pages start at one. Rows and columns start at zero. For a merged cell, use its upper-left address. The private JSON contains the saved text, source boxes, possible row label, section rows and local headings. A sign and its digits may occupy separate cells. Edits can change these associations. Check the source before relying on a value. The command leaves the project unchanged.

The `trace.target` address identifies the cell. Each item in `trace.links` points to a related cell in that same table. The decimal in `trace.amount`, when present, leaves units as printed. For instance, a heading may specify thousands. Trace does not multiply the decimal. The table can have missing headings, an uncertain section or a unit on an earlier page. Inspect neighboring pages when a statement continues. Save a draft before tracing the new text.

The session form and response limits are documented in [Studio session](STUDIO_SESSION.md#inspect-one-cell).

### Check forms and covered text

`inspect --page N` can include an `overlays` survey. Each item records the annotation index, kind, hidden flag and optional page rectangle. Links are read separately. The survey records widget and annotation presence without copying field values or note contents into the survey. A signature field can be empty. Studio does not verify signatures or establish that a redaction was applied.

Studio can add one picture of the visible form fields and nearby labels without assigning words to fields. An existing page view or large picture covering the fields can serve instead. An incomplete survey calls for a full-page view. Compare the rendered appearance with the PDF. A text-only export can omit answers shown only in the picture.

Studio can exclude a word as `covered` when a fill or visible markup or redaction rectangle encloses the whole word and the rendered pixels are nearly uniform. Hidden words also require a dark surface. Partial covers and uneven backgrounds can escape this check. Excluded words remain in the source evidence. Check the PDF, extracted text and images for confidential material before sharing any project or edition.

**Text beneath a painted label.** Removing one PDF text object in memory can leave the visible page unchanged. Studio checks bounded windows where one or more later filled paths enclose an earlier visible text object. A fully transparent fill with no stroke contributes neither a cover nor a table rule. The reader applies this check both when inspecting text objects and when collecting page geometry for import and export. A stroke can have its own opacity. Stroked paths and paths with unknown opacity remain subject to inspection. When a single closed four-sided clip puts the paint entirely outside the text and its inspection margin, Studio skips that comparison. Touching or uncertain bounds still get checked. It compares pixels with and without each object and requires evidence that removing the enclosing fills reveals ink from that text. White lettering can disappear against white paper even after removing a cover. If the first comparison is inconclusive, Studio repeats it on a black background within the original page budget. This second comparison can only confirm a hold. A visible or uncertain result on black still stops the import. If confirmed, Studio keeps the original evidence in the private project. The page’s `covered_text` binds each affected PDF object to its original word slots, including words that span objects. Studio marks those words as covered and requires review even when a later caption interrupts a solid fill. Direct parsing and the PDF job preflight stop on a confirmed run. An incomplete direct-object check can also stop import. Reimport older projects if their source slots cannot be checked. An unfinished PDF extraction requires the same layout, configuration and reader on resume. After extraction is complete, installing or removing an OCR engine does not change the saved reader identity. The source check still runs. The check covers direct page objects. A partial overlap, a nested form, bitmap, invisible text layer or complex clipping can still hide information. These checks cannot certify redaction.

**Inspecting retained PDFs.** The library checks the retained digest on the open file used for PDF inspection and rechecks the file and path before reusing extraction work. A changed source stops the job. A narrow filled path can still cover a full text object. The reader now considers positive-width and positive-height fills even below one point. Page rendering and short comparison windows have limits. Inspect the original for partial covers, complex artwork, hidden text and changes to forms. Studio checks for a stop request again just before publishing an import or a reread.

**Inspect dark marks.** Run `studio dark-regions PROJECT --page 5 --page 8` to review 1–32 distinct PDF pages, in order, without OCR. The JSON reports dark horizontal bands, uniform gray panels and explicit redaction annotations separately, including hidden annotations. The reader requires a confirmed page rotation and bounding box for geometry. Compare each rectangle with the retained PDF. Coordinates are top-left display points. Intersections refer to zero-based original word slots, including excluded slots. A partial intersection describes geometry only. The report contains no word strings or annotation contents. Keep it private. Status `possible_marks` or `incomplete` exits 2. Status `no_candidates` exits 0 and covers only the selected pages. The reader can miss slanted, thin, interrupted or light marks, and flag lines, headings or images. Scans may lack any underlying word slots. This command never removes text, clears a hold or certifies a redaction. Store and review the project on a trusted local volume without concurrent writers. On Windows the inspection opens the retained PDF with read sharing only.

## Gather more optical evidence

```sh
./librarian studio reread "$p" --plan-only > "$work/regions.json"
./librarian studio reread "$p" --mode focused --reader vision --output "$work/second.librarian"
```

`--plan-only` prints the plan without loading engines or writing files. It excludes `--output`. To execute, replace `--plan-only` with `--output` and an unused path. Studio plans again. Use the same `--revision REV` both times to pin the input. `--pages 1,3` limits work to those one-based PDF pages. Omit it to consider all pages.

`--mode missing` selects unread placements needing text. The default `focused` adds suspect text crops to check existing word positions. `all` selects every unread placement. Both `focused` and `all` can probe list markers. Check `protected` for pages skipped because of edit history.

The child retains all pages, a verified copy of the PDF, history, assets and marks. Studio writes a new `raw.md`. No AI edition carries over. A rebuild that would redirect saved edits fails. Use the child’s path and revision for further work.

**Indexes with leaders.** Studio checks for an Index title on the current or facing page, paired Page labels or an opening letter, a clear gutter and two columns of aligned references. It reads each column down before crossing to the next one. A letter above a lone heading helps identify its indented children. The reader fits the text lines before attaching stray leader marks and uses the aligned page numbers to separate adjacent subjects. An isolated mark beyond a page number stays in the same line without changing its boundary. The reader preserves the printed slots and does not correct damaged digits. A detached printer’s imprint stays after both columns. Check misread digits, wrapped subentries and the occasional missed divider against the scan. The original rows stay in the project.

### Missing alphabetical headings

**Index letters.** In the terminal choose **Reread locally → Dividers**. Use `studio reread book.librarian --mode dividers --plan-only` to see candidate gaps before the first entry for each missing letter. `--pages` limits the pages to render. Replace `--plan-only` with `--output letters.librarian` to make a copy. The mode skips protected and sensitive pages, runs without a cache and rejects `--fresh`. It requires a recognized index with at least two different uppercase Latin letter headings on consecutive eligible index pages or a single eligible page. Only entries with optical text qualify. The normalized mark needs one connected component carrying at least seven eighths of dark pixels. An upright single letter must match the source initial, ignoring case, and score at least 0.5. This is a filter. Engine scores are not calibrated probabilities. Studio adds the uppercase form in the copy. Existing row IDs and words stay in place. Compare the result to print. `reread.json` records `divider_readings` with the source slot, ink box where available, optical tokens, confidence, outcome and any new slot. Disagreements stay out of the text. Page `index_letters` in `blocks.json` preserves each inserted slot, following entry slot, original letter, reader and any reader ID alongside the word’s position and confidence. Further rereads retain this evidence while those word slots exist. A full-page rescan replaces them. Automatic tries fast Apple Vision first on macOS. `--reader tesseract` uses single-character recognition in the full CLI with local English data. `studio clean --reread` does not accept this mode.

### Selective OCR and page structure

In the terminal choose **Reread locally → Selective** or **Reread locally → Structure**. Enter comma-separated PDF page numbers or leave the field blank for all eligible pages. Name an unused sibling folder. Review the work and skipped pages, then choose **Reread and open new project**. Neither mode prompts for a cache policy.

```sh
./librarian studio reread "$p" --mode selective --pages 1,3 --plan-only
./librarian studio reread "$p" --mode selective --pages 1,3 --reader vision --output "$work/ocr.librarian"
./librarian studio reread "$work/ocr.librarian" --mode structure --plan-only
./librarian studio reread "$work/ocr.librarian" --mode structure --output "$work/layout.librarian"
```

Either mode can run on its own. To use both, review the OCR copy before applying Structure to it. Execution with eligible work requires PDFium. `studio clean --reread` accepts only `focused`, `missing` and `all`.

- **Selective** runs local OCR on unread image regions the parser selects. The desk asks for a reader. The CLI defaults to `auto`. Review added words and conflicts. Some images may remain unread. The desk reports pending OCR across the copy. Check `pending_ocr_pages` with `studio inspect`.
- **Structure** uses installed models to infer layout and tables from rendered pages and existing words. It runs no OCR and rejects `--reader` even for plans. Missing models stop execution on eligible pages. Check reading order and tables against the PDF.

On Mac, choose **Reread** and **Review plan…** before saving either pass. The CLI polls for interruption during planning and between operations, including the final reversible save step. An active engine call can take time to return. If a stop arrives after publication, check the saved copy.

Both modes require a new destination outside the original project. They leave the input unchanged and run without a cache. `--no-cache` is optional. `--fresh` fails even with `--plan-only`. Both skip pages with edit history (including undone edits), covered text, redactions or missing or incomplete annotation checks. These pages appear in `protected` and remain in the copy.

Studio can classify a scanned title at the bottom edge as a footer when established footers on both sides support it. Check the transcript for running matter omitted from the reading copy.

A copy includes every PDF page, including protected pages outside the selection. The raw transcript can include text from before manual edits. Treat the project as private. The desk asks for confirmation when the source has sensitive pages. It blocks submission of a page list that overflowed the input field. Review and edit the list before continuing.

Selective and Structure check embedded words on eligible pages for covering fills, including alternatives outside visible blocks. This check runs before OCR or layout inference. It can stop a reread of an older project. Inspect the source PDF and import a fresh project. A reread carries over validated inspection IDs. A saved inspection applies only when the current pair identity matches. An invalid inspection file prevents publication.

With `--json --job-errors`, a failed source check returns `refinement_check`. A change to a protected continuation returns `protected_continuation`. Both include a one-based `page` in `librarian.failure.v1`. The affected page can be outside the selection. `studio clean --reread` reports nonempty `detached_pages` alongside the cleanup result.

After any reread, check `detached_pages` in `reread.json` or **Check page breaks** in the desk. These list pages where a paragraph or table lost its continuation. The list can include an earlier page outside the selection. If detaching would change a protected page, the reread stops without publishing a child. Open the indicated page and the next page with visible text. Check the last word, including a possible printed hyphen, or the table boundary. A line-end mark can reappear when the word provides matching evidence.

### Read the plan and report

The plan gives the `parent` revision, `mode` and `protected` pages. Execution returns a report and saves it as `reread.json` in the child. It includes `project`, `version`, `plan`, `pages_rendered` and `elapsed_ms`.

| Field | Meaning |
| --- | --- |
| Plan `pages`, `regions`, `marker_probes` | OCR and marker work by page, total regions and total probes. Each entry gives `page`, `regions` and any `marker_probes`. Each region gives `bbox` and a zero-based `placement` or `null` for a line check or full scan. Structure returns `pages` as `[]` with both totals zero. |
| Plan `structure_pages`, `structure_skipped` | Layout candidates and a map from skipped page numbers to `unopened`, `no_readable_words` or `sideways`. Protected pages appear separately. Each field is omitted when empty. |
| Report `detached_pages` | PDF pages where Studio removed a continuation after a change to its target. Omitted when empty. |
| Report `structure_pages` | PDF pages processed by the layout models. Omitted when empty. |
| Report `reader`, `reader_id`, `cache`, `cached`, `recognized` | OCR engine and identity, cache policy, hits and new OCR calls. For Structure the reader fields are `null` and both counts are zero. |
| Report `words_added`, `new_conflicts`, `list_markers_found`, `marker_pages_cached` | New active OCR words, new conflicting readings, detected markers and pages read from the marker cache. |

With `--progress`, `phase` is `reread` and `page` is the current PDF page. `done` and `total` count OCR regions for Selective and eligible pages for Structure.

If either mode finds no work, the desk returns without saving. CLI execution saves a child with unchanged readings and loads no OCR engine. Saving a child still uses PDFium to inspect retained PDF text on every page, including pages outside the plan. A scan that replaces an entire page discards that page’s old readings. The saving record gives zero for `done` and `total`.

When reading finishes, the next progress record carries `step` set to `saving` and omits `page`. Reconstruction, history replay and publication can still fail. Studio checks cancellation again at the publication boundary. Wait for the final exit status before opening the result.

### Replace selected pages from visible print

When a layer contains text on an apparently blank page, compare it with the PDF first. In the desk choose **Reread locally → Scan pages**. From the CLI, use one-based PDF page numbers, including any cover. For example, to check pages 12 and 20 on a Mac with Apple Vision, run the plan and inspect `protected` before creating the copy.

```sh
child="$work/checked.librarian"
./librarian studio reread "$p" --scan-pages 12,20 --plan-only
./librarian studio reread "$p" --scan-pages 12,20 --reader vision --no-cache --output "$child"
./librarian studio audit "$child"
```

Use `--scan-pages` on its own, without `--mode` or `--pages`. Each selection replaces the entire page reading in the new project. The copy drops that page’s previous text, links and document outline entries. The PDF stays intact. Other pages keep their layout. Choosing `--no-cache` leaves the original OCR cache alone.

One protected page stops the entire request. Protection includes edit history (even after undo), covered text, redactions and incomplete annotation checks. Check the plan, remove any protected page numbers and try again with an unused destination.

Inspect `reread.json` in the child. `words_replaced` and `words_added` count active words before and after the scan on the selected pages. `recognized` counts new OCR calls, including empty results. When present, `scan_no_text` lists PDF pages where the reader returned no active words. Verify them against the page images before relying on either edition. An empty result cannot establish that a page is blank. A mixed project from a partial rescan cannot serve as the independent full scan for `--against`. Use `rip --ocr scan` for that comparison.

## Review and mark readings

```sh
./librarian studio plan "$p" > "$work/plan.json"
./librarian studio review "$p"
```

Compare the current and alternative readings with the PDF. `source` distinguishes `alternative_ocr`, `document`, `english` and `recovery`. The last group includes damaged short words and split words in running text on scans. These require human confirmation. An alternative may be wrong or the source may contain the printed spelling. `offset` counts UTF-8 bytes within a block. Use `review`, context, page, word references, reason and support. By default each `unresolved` entry gives only the page and reason for an optical disagreement that could not be anchored safely. Inspect `unaligned`, `conflicts` and `protected_blocks` separately. The question count measures available choices only. A project with no questions can still contain OCR errors or missing text.

A short cover caption can contain a raised digit or asterisk from the hidden text layer. Studio preserves the character alongside its word in the transcript. If an optical reading shows the word and a registration or trademark symbol together, the pair requires a human decision. Inspect both source words before approval. A crowded or disputed mark can leave the choice unresolved. Always check a possible footnote against the page. When an older project has a different word order, Studio can move the conflict to `unresolved`. A saved bookmark stays in the project and applies only when the same choice is available again.

When nearby lines disagree on their first letters at the same margin, inspect the binding. Studio reserves these choices for a person even when one spelling looks more likely. A bookmark still identifies the same reading. Refresh the plan before accepting changes.

Use `studio plan PROJECT --include-alignment` to distinguish open questions from inspection work. Count questions with a null mark and count unreviewed entries in `inspections.entries` separately. An inspection records a source check and leaves the reading unchanged. See [Private OCR inspection](STUDIO_SESSION.md#private-ocr-inspection) for `studio inspection`, `inspections.json` and stale statuses.

For private diagnostics use `studio plan PROJECT --include-alignment` or set `include_alignment` to `true` in the session plan request. This restores both readings and their source slots to each `unresolved` entry. They may include hidden text. `alignment.unresolved_indices` gives zero-based positions in `unresolved`. `alignment.non_ocr` supplies additional failed matches with their source. Keep this material local. Evidence rows have no question numbers and cannot be accepted.

The current status line shows your mark or selection. The saved line gives the decision, how it arose and any bookmark in effect when cleanup ran. An unknown source is possible with earlier editions. Filters for saved decisions refer to the edition. A new mark changes your current review. Bulk selection excludes manual questions, existing marks and choices that came from saved marks.

In review, move with Up/Down or Tab/Shift+Tab. Left/Right jumps ten in long lists. Page Up and Page Down scroll. Press `p` to save the original page as a PNG outside the project. `u` switches between questions and Evidence when both are available. Press `i` on an eligible pair and confirm to save or reopen an inspection. This changes status only. Evidence includes unresolved OCR and unaligned non-OCR proposals. Return to questions to make decisions. `f` cycles filters. Review opens on Pending when any question has neither a live mark nor a selection. Marking or selecting a row removes it from Pending. When Pending empties, press `f` for All. Use `k` to keep, `d` to defer and `c` to clear a mark on an unselected question. Marks save immediately. Enter or Space toggles an unmarked alternative. `s` offers to add eligible recommendations across filters. `z` reverses a selection step. `a` asks to apply all selected alternatives together. Confirm with `y`. Esc or Ctrl+S asks before discarding pending selections. Saved marks remain. Applying a selection advances the revision and closes this edition for review. Check unselected recommendations first. Undo the applied transaction in the block list.

In a saved AI edition, press `h` to show just the readings held for human review. Press it again to return to the previous filter and position. A held preference can favor either reading. Check the original before making a choice. These rows always stay out of bulk suggestions, and the held view disables the bulk shortcut. If an exact pair is active, press `m` to leave it first.


On macOS run the interactive command directly in your terminal. If your shell script redirects input, use the terminal device printed by `tty` before the redirect. macOS can reject keyboard events on the `/dev/tty` alias.
`studio check-held PROJECT --edition EDITION --manual-only` checks unmarked manual questions within that edition. Its `librarian.manual_optical.v1` report uses the original question numbers and the same controls as the default report for held readings. Multiword changes, ambiguous boxes and protected pages cannot confirm a reading. The check treats a scan as ambiguous when it covers more than a quarter of another word’s width and at least half the shorter box’s height. A difference with `matches_alternative` supports only the indicated occurrence. The check leaves every question unchanged. Numbers still require a human decision.

In `studio review`, press `r` to browse repeated changes in the current filter. Select a pair, then a location. Each location keeps its question number, context and review state. Use the arrow keys to move between matches, `p` to save the source page and `m` to return to the filter. Opening the list does not select an edit.

To check a repeated OCR error, press `m` on a question. The list narrows to that exact current and alternative text within the active filter. Case, punctuation and direction matter. The original question anchors the group even after you mark it. Press `m` again to clear the group, including when the list is empty. Review each occurrence separately. `s` is unavailable in this view. Applying or undoing selections still works across filters.

For scripts, preserve one-based positions in the original `questions` array across sorting and filtering. For example, defer question 1 if present. Refresh the plan after any interactive changes.

```sh
./librarian studio plan "$p" > "$work/current.json"
plan=$(plutil -extract plan_id raw -o - "$work/current.json")
marks=$(plutil -extract mark_revision raw -o - "$work/current.json")
./librarian studio mark "$p" --plan-id "$plan" --mark-revision "$marks" --questions 1 --status later
```

`--status` accepts `keep`, `later` or `clear`. Reload after each mark or conflict. Keep and Later both prevent selection and skip model comparison for that question. Clear a mark before selecting its alternative. Already saved editions remain historical. The review screen labels an earlier suggestion excluded by a live mark. The plan output suppresses that recommendation. Clearing a live mark restores eligibility for a previously assessed question. Marks refer to particular readings. They do not prevent manual text edits.

Use `studio accept "$p" --plan-id "$plan" --mark-revision "$marks" --questions 1` to commit a reviewed alternative immediately. Supply the two identifiers from the same fresh plan. For a separate proposal, `studio select "$p" --plan-id "$plan" --mark-revision "$marks" --questions 1` emits a patch using the displayed marks. Use comma-separated numbers for multiple choices. Inspect the patch and apply it separately. Preserve its `mark_revision`. A subsequent change to marks will invalidate the patch. A partial edit in the same block can leave another choice available when the original reading still aligns unambiguously. Always refresh offsets and question numbers after saving.

### Compare questions with a saved scan

Start with the project containing embedded text. Save an independent page scan of the same PDF once. Both projects must have the same source digest, page count, page dimensions and PDF-to-view transforms.

```sh
scan="$work/optical.librarian"
./librarian rip "$pdf" --ocr scan --reader vision --output "$scan"
./librarian studio plan "$p" --against "$scan" > "$work/compared.json"
./librarian studio review "$p" --against "$scan"
```

For an existing assessment, add `--edition "$work/proof"` to either Studio command. `--against` reads saved input words. It runs no OCR and leaves questions, plan ID, marks, recommendations, selection rules and the saved edition unchanged.

Review shows the number of choices with scan differences. Check each flagged reading against the PDF, especially digits. The plan adds `optical_evidence` with the scan `revision` and a `questions` object keyed by one-based question number in the full plan. The top-level `revision` identifies the main project. Without `--against` the object is absent.

| Field per question | Meaning |
| --- | --- |
| `page` | One-based page in both projects. |
| `original`, `optical` | Zero-based word slots on that page in the main project and scan respectively. Use `studio inspect PROJECT --page N --words` on each. |
| `matches_alternative` | True when the scan text equals the alternative exactly. False when it differs from both readings. |
| `numeric` | At least one of the three readings contains a numeric character. A punctuation change alone can qualify. |

Only single-slot questions whose current text equals the original input qualify. The selected embedded word and live scan word must locate each other uniquely and differ in text. Studio skips pages marked sensitive in either project and scan slots with conflicting alternatives. Any conflicting alternatives for the original slot must all equal the proposed reading. A missing key gives no assurance of agreement. Use `studio audit "$p" --against "$scan" --include-alignment` for the wider input comparison.

## Jump to a heading

**Navigate sections.** `studio sections PROJECT [--offset N] [--limit N]` lists visible headings in this revision in reading order. Skip zero or more entries. The default page size is 50 and the maximum is 200. `studio sections PROJECT --at BLOCK_ID` returns the enclosing path for one visible block, outermost first. A block before the first heading can have an empty path. Hidden, removed and unknown IDs fail. Each item includes the heading and last visible block IDs, inclusive PDF pages, heading level, parent ID and layer. Contents and index entries have their own hierarchy. Levels follow Markdown, from 1 through 6. The list reflects heading edits, undo and redo. It leaves the source map unchanged.

**Reading index margins.** On a two-column index with aligned locators, the reader keeps short instructions above the page labels unless a marginal folio and optional centered title support a running header. Only an isolated label next to the opening initial is set aside there. An ambiguous digit in the gutter can make the reader decline this layout. Small outlying marks keep their source slots. A heading, label or page reference still needs a source check before use.

**Small print below an index.** A slanted line can leave short digits on a separate baseline. Studio checks adjacent word boxes before combining a detached imprint. If the boxes overlap horizontally or sit on separate lines, it keeps the original rows in vertical order.

**Index entries and headings.** In the section navigator, a later index entry alone cannot promote a single lowercase token in ordinary native body text to a heading. This keeps short words between examples and named command results under their actual section. Earlier contents, distinct typography, numbered sections, scans and author bookmarks retain their own evidence.

**Find headings.** `studio sections PROJECT --query "menu commands"` filters the current heading titles before pagination. Matching lowercases the text and collapses whitespace. The phrase must contain a nonspace character. The session `sections` action accepts the same optional `query`. Do not combine it with `at`. The one-based `ordinal` of a heading refers to the unfiltered list for this revision. It stays the same in a filtered list and in an enclosing path. A new revision can change it. Use the block ID and revision to jump.

**Section navigator.** In the Mac app, ⌘J opens Sections. Type part of a heading, press Return or ↓ to focus a result, then press Return to jump to its block. The page number is the PDF page. The path above the list follows the selection or the first visible block on the page. Choose a parent to jump up. Edited titles carry a green dot. The path and results use saved changes in this revision. Find (⌘F) also searches body text.

In **Inspect and edit blocks**, press `s` to open the list. Use the arrow keys or Tab and Shift+Tab, then Enter or Space to go to that block. Esc returns to the current selection. The session accepts the `sections` action with optional `offset` and `limit`, or `at`, inside the revision request. Use `studio section-schema` or the session action `section_schema` for the entry schema.

## Save a source-linked transaction

```sh
./librarian studio template "$p" > "$work/edit.json"
open -e "$work/edit.json"
```

Run `./librarian studio schema` without a project or send the session `schema` action. Use the worker’s current `blocks` and `patch` schemas to build the editor. Keep the project’s saved schemas intact. Runtime checks also apply.

Save plain UTF-8 JSON. Preserve `schema` (`librarian.patch.v1`), `source_blake3` and `revision`. Verify that the revision matches the page you edited. Fill `changes` in execution order. Substitute the inspected ID and exact current text in this example array.

```json
[{"op":"text","id":"BLOCK_ID","before":"CURRENT TEXT","after":"CORRECTED TEXT"}]
```

| Operation | Editor rule |
| --- | --- |
| `text`, `cell` | Supply exact `before` and replacement `after`. Address a merged cell by its top-left `row` and `col`. |
| `split`, `join` | Split at a UTF-8 byte boundary in `before` with a `new_id`. Join the next visible paragraph on the page using `next` and `next_before`. |
| `structure`, `reorder`, `remove` | Supply a role and heading level 1–6 for headings. Reorder after a same-page ID or use `null` for first. Removal retains evidence. |
| `place`, `crop` | Set the destination box or the source image crop separately with `bbox`. |
| `insert_crop` | Supply a new `id`, `page`, `bbox` and `alt`. The rectangle sets both the original PDF crop and its initial placement. Use `place` to move it independently. No PNG staging is needed. Check the entire crop for sensitive material. |
| `insert_text`, `alt` | Insert a text block or edit a picture label. |
| `insert_image`, `replace_image` | Use `studio image PROJECT FILE --revision REV` first for image data. Pass the returned `asset` digest. Staging alone leaves the revision unchanged. |

Use `alt` to describe a figure. `alt` and `place` keep automatic cropping and source labels. An explicit `crop` disables automatic trimming and keeps only whole label words inside the box. `replace_image` drops the crop and any description inherited from a linked caption. Check any description you supplied yourself. It survives replacement even if it repeats the caption.

In eligible OCR tables, editing one cell replaces its printed-symbol image or warning with the submitted text. This includes blank and unchanged values. Other cells remain eligible. Rows and columns start at zero.

New IDs start with `user-`, contain 6–96 ASCII letters, digits, underscores or hyphens in total and must be unused. Unknown patch fields fail decoding. Submit 1–16,384 changes in at most 16 MiB. Use `-` as the patch path for stdin.

```sh
./librarian studio apply "$p" "$work/edit.json" > "$work/saved.json"
rev=$(plutil -extract revision raw -o - "$work/saved.json")
./librarian studio undo "$p" --revision "$rev" > "$work/undone.json"
rev=$(plutil -extract revision raw -o - "$work/undone.json")
./librarian studio redo "$p" --revision "$rev"
```

Run each step only after the previous one succeeds. `apply` validates the source, revision and operations as one transaction. `apply`, `undo` and `redo` return the version directly. `inspect` nests it under `version`. Treat `revision` as opaque. `sequence` counts events including undo and redo. Use `can_undo` and `can_redo` for controls. A new apply clears redo.

Before undo or redo, run `studio inspect "$p"` without a page. `history.undo` and `history.redo` each describe the next transaction or return null. For large transactions, check `count` and note the first change's `op` and one-based `page` if available. A first cell edit also gives zero-based `row` and `col`. Reopen that page after the operation. Undo and redo cover the entire transaction across pages.

On a stale revision, preserve the draft, reload the blocks and reconcile. After a lost response or unconfirmed durability, inspect before retrying. A write may already have committed. Studio checks the PDF against the map, the map against history and the history checksum when present. `legacy_history` flags an earlier history without that checksum. Restore an intact copy on mismatch. Digests alone cannot establish authorship.

## Compare two saved revisions

Use two Studio project directories. Each contains its original PDF, block map and edit history. If you need an earlier state, retain a separate copy of the project at that revision. A revision argument checks the current state. It never rewinds history.

```sh
umask 077
./librarian --json studio compare-schema > "$work/compare.schema.json"
./librarian --json studio compare "$original" "$revised" \
  --left-revision "$original_revision" --right-revision "$revised_revision" \
  > "$work/review.json"
```

Get the revision strings from `studio template` or a save receipt. Omit either pin to accept its current saved revision. Use a fresh output path. Read the report only on success. Keep it private. The report includes excerpts even though the form and annotation sections omit raw names, values and comment bodies. The usual publication checks apply to both projects. `--sensitive-copy` allows a restricted internal copy when those checks call for one.

For read-only review in a terminal, run `./librarian studio compare --interactive "$original" "$revised"`. The same revision pins and publication checks apply. Choose either interactive review or JSON output. During a long comparison, Escape requests a stop at the next checkpoint.

- Use ↑ and ↓ to choose a group. Use ← and → to visit individual findings in that group. Home and End select its first and last finding. Each group remembers its position.
- Use Page Up or Page Down to scroll the detail. Home and End go to the first and last item in a group. Press `c` to check coverage and again to return. At 78 columns or wider, Enter toggles the group list. Escape restores a collapsed list first, then exits. Narrow terminals use the full width for details. The inspector needs at least 44 columns and 10 rows.
- Read the coverage summary even if no text changed. It lists tentative pairs, unpaired pages, unverified attachments and limits on appearance checks. Check each unresolved page against the originals before relying on the result.

For table passages the byte range is in the cell's text. A manually changed reading does not inherit the original words as proof of its replacement. When the visible text matches but only one side depends on an edit, look for `source_evidence`. This group also includes aligned cells with equal readings and different excluded hidden text. A cell in an edited table with unavailable edit history is treated conservatively as edited. `hidden_overlap` reports the count and sampled slots of excluded PDF words centred in that cell. A hidden word can occupy the same area as a visible reading. The position alone cannot confirm what was printed.

Read `librarian.comparison.v1` in four parts.

1. **Identity and pages.** Check both source and base digests, revisions and journal lengths. Page numbers start at 1. Each page occurs once per side. A null partner means no reliable pairing was found. Check for split paragraphs and changed pagination before calling a page missing. Review tentative pairings and ambiguous order against both originals.
2. **Readings and layout.** Review rewrites, spacing, table cells, OCR and image findings separately from placement, reflow and classification. A moved paragraph needs a distinctive run of words. Repeated language can leave the order in doubt. For an aligned table, matching cell text can still produce an OCR evidence warning when the underlying words switch between native, hidden and optical readings. An OCR disagreement alone cannot establish that the printed clause changed.
3. **Appearance.** When both verified PDF digests, page numbers and page dimensions match, `identical_source_pages` counts the pair without rendering it. The comparison still checks the saved readings, fields and annotations. The renderer checks every other pair, including text-rich pages, with a maximum edge of 1,280 pixels. `exact_raster_matches` counts only pairs whose rendered pixels matched. The box encloses changed pixels on a shared grid. Different page sizes require a whole-page check. A matching render can miss fine detail and hidden text. Project edits never alter the source raster.
4. **Fields and annotations.** Compare field values, individual button states, shared selections and attributes. Distinguish a changed group from a changed mark. Check unreadable values, incomplete pages, unverified pairs and omitted detail even when no differences appear. Field names can change between editions. A widget comparison does not validate XFA datasets, scripts or signatures. The report counts document attachments visible to PDFium as `unverified_attachments` on each side. It leaves file and media annotations unverified even when their captions match. Inspect embedded files separately. A zero count does not rule out other embedded content.

Review `appearance.differences` on the original grid. For a pair of equal size, `raster_dimensions` gives width and height in pixels. Each of up to 12 entries in `locations` gives a rectangle in page points, a half-open `pixels` rectangle `[left, top, right, bottom]` and a count of changed samples. The origin is the top left. The entries are disjoint and their counts sum to `changed_pixels`. They retain changes along page edges. A resized pair has no common grid.

A picture with no text can match by a unique identical crop on linked pages of equal size. `changed_crops` lists up to 24 paired blocks with different page pixels inside the same crop. `omitted_crops` counts additional matches with changes. The counts can overlap. A change can come from a stamp, field, label or other mark over the picture. Zoom in before deciding what changed. Two unchanged source images can still have different printed surroundings.

To highlight a passage, use its page, block ID and optional zero-based cell coordinates. Byte offsets are half-open UTF-8 ranges in that block or cell. `words` points into the original page word array. Prefer its boxes for exact ink, especially for repeated amounts. `source_bbox` can cover a whole cell or crop. `placement` is the editable block position. Coordinates use the top-left page origin. An edit or empty span can have no corresponding original word. Never guess its position by searching for the excerpt.

Counts include changes beyond the 4,096 detail limit. Later wording or value changes can replace earlier layout entries and evidence about matching text. A table whose grid could not be paired keeps its own review priority. Each excerpt holds up to 320 characters and 48 word references. Check `omitted`, `clipped` and `more_words` before using a short report as a review checklist. For the full text and geometry use `studio inspect PROJECT --page N --words`.

## Check a transferred kit

From a trusted installation on macOS or Linux, run `librarian studio verify-kit KIT --sha256 HASH`. For a standalone kit use the directory with `SHA256SUMS`. For a Mac app use `Librarian Studio.app/Contents/Resources/Runtime`. Supply the approved SHA-256 of `SHA256SUMS` from an independent record. A digest obtained from the incoming folder only describes that folder. The verifier reads the files without running the copied CLI. Check the full app signature, publisher, external models and licenses separately.

## Verify optional standalone inference locally

Check `./librarian studio clean --help` on the installed executable. A `rank-only` build requires `--model-file PATH` and defaults to its sole profile, `likelihood`. It uses the sibling `librarian-rank`. A missing helper has no chat fallback. The desk asks for a local GGUF file. Verify the executable and weights against trusted digests before use.

Builds with chat support also accept `--ranker PATH` for a trusted likelihood helper or `--llama-server PATH` for standalone chat. Choose one. With `--model-file` alone these builds prefer the sibling ranker and default to scored chat when it is absent. Specify `--profile likelihood` to require ranking. Helpers run with the operator’s file permissions.

```sh
model="$HOME/Models/reader.gguf"
shasum -a 256 "$model"
```

Use a document whose plan contains an unmarked choice eligible for inference. In the following example, the helper and the weights have already been verified. Check `review.json` for requests, reused decisions and comparison evidence. A cached choice or an empty queue does not exercise the model.

```sh
./librarian studio clean "$p" --output "$work/proof" --fresh \
  --model-file "$model" --profile likelihood --threads 3 --progress
./librarian studio plan "$p" --edition "$work/proof" > "$work/assessed.json"
./librarian studio review "$p" --edition "$work/proof"
```

Restricted Studio discovers inference tools beside its executable. With the full CLI, a server can also be found under `/opt/homebrew/bin`, `/usr/local/bin` or `/usr/bin`. Inspect `doctor` for candidates. `--threads` defaults to 3 and accepts 1–64. The local comparison helper uses process pipes. Studio launches a chat helper on a private temporary Unix socket with `--offline`, one parallel slot and reasoning disabled.

For a small Mac or a CPU-only machine, use `--model-file PATH --low-memory` with the full CLI. The terminal offers the same choice under **Scored · Low memory**. This selects local text chat even if a ranker is installed. It uses one thread unless you set `--threads`, a 1,024-token context, batches of 64, no GPU offload and no warm-up. The model still needs to fit. Use the ordinary chat mode for a model that needs more context. The private service, vision and likelihood paths are unchanged.

Changing the execution mode can change a close comparison. The reading edition records the selected low-memory runtime and keeps its decisions separate from ordinary chat. The source project retains the original readings.

In the clean JSON report, `preparation_work` gives wall times in microseconds for publication checks (`audit_us`), hashing local model weights (`weights_us`) and hashing the executable (`executable_us`). A zero hash time is expected when there are no local model files to check. With `parallel` set, publication checks and hashing can overlap. `join_us` measures how long the caller waited for the hash worker after the checks. Use `stages_ms.prepare` for elapsed preparation time. Adding the counters can count the same interval twice.

Within `preparation_work.source`, `paint_us` measures native paint checks and `ink_us` covers the embedded text check, including source verification. `ink_reused` means an earlier check for the same project reading was reused after checking source bytes. `previews` and `details` count pages at each resolution. `helper_previews` is a subset of previews. `preview_us` and `detail_us` count the time the caller spent obtaining pixels, including waiting for a helper. Work done by a helper while the caller was busy can be hidden in those numbers. `support_us` counts the time spent matching ink to the current word boxes. These three times are part of `ink_us`.

The local ranker scores the two supplied readings in context. It generates no replacement text. The chat backend prompts for a choice between the same readings. Studio constructs changes from the plan. Review-only and marked questions bypass inference. `--page N` limits decisions while exporting the full edition. Optional `--reread focused` creates `<output>.read.librarian` first. `missing` and `all` are also available. `--reader` requires `--reread` on `clean`. `--page` limits that reread too. Review the resulting edition against the child project. During combined cleanup, changes to either project or its marks can prevent publication. The receipt records `parent_revision` for a successful combined run. A new run directly on the child is independent of the parent.

### Optional private service

This path requires a build with chat support. For a disconnected workflow keep the bundled ranker. To use an authorized service, choose `--endpoint` and `--model` together. The selected service receives document excerpts. Authorize transfer and verify isolation, logging and retention before use. For an existing Unix socket use an absolute path without whitespace, empty components, dot segments, URL escapes, backslashes, query or fragment.

```sh
./librarian studio clean "$p" --output "$work/socket-proof" \
  --endpoint "unix://$HOME/run/reader.sock" --model reader
./librarian studio clean "$p" --output "$work/private-proof" \
  --endpoint https://10.0.0.8:8443/v1 --model reader --service-revision r2 \
  --ca "$HOME/Certificates/reader-ca.pem"
```

TCP requires literal IPv4 or bracketed IPv6, optional port 1–65535 and at most the `/v1` base path. HTTP requires loopback. HTTPS also allows RFC 1918 and IPv6 unique-local addresses. Use a certificate valid for the IP. HTTPS `--ca` adds PEM trust roots up to 2 MiB in the CLI or 1 MiB in the desk. `--use-local-token` reads a nonempty printable ASCII bearer token without whitespace from `LIBRARIAN_LOCAL_TOKEN`. Keep secrets out of arguments and reports.

The client posts nonstreaming requests to `/v1/chat/completions` with proxies, redirects and automatic retries disabled. Connection timeout is 10 seconds, request timeout 300 seconds and reply limit 4 MiB. A returned model ID must match. An omitted ID leaves the model unconfirmed. Change `--service-revision` when weights change under an alias. Use a nonblank label up to 256 bytes without control characters. Service identity depends on the endpoint, model, revision and added CA. It cannot verify remote weights.

### Interpret the comparison

In `likelihood`, scores are differences in log likelihood. A total difference of at least 6 and a difference over the changed tokens of at least 2 recommend the alternative. Differences of at most −6 and −2 keep the original. Otherwise Studio requests review. Scores depend on weights, tokenizer and context. They are not probabilities of transcription accuracy.

For chat, Studio checks both choice orders unless the first answer is invalid or abstains. `--profile scored` requests one token with log probabilities. Mean signed log odds of at least 0.8 recommend the alternative and at most −0.8 keep the current reading. Intermediate scores need review. `portable` defaults on services and requires consistent single-token choices across orders. `structured` requests strict JSON Schema with a 32-token limit and allows `?`. Invalid answers and abstentions need review. Publication fails if every newly attempted question returns an invalid answer.

These thresholds give preliminary decisions. When both readings remain plausible, Studio can hold either `recommend` or `keep` for human review. For candidates from OCR, the document or the English lexicon, Studio holds either decision if removing one letter from the longer word gives the shorter word exactly. `review.json` records `held.reason` as `plausible_readings` and preserves `held.model_decision`. The attached plan reports the preference in `origins[i].held` and the final disposition in `decisions[i]` as `review`.

The Rust selection API checks the full proposal against the current plan even on untouched blocks. Reusing a source location with a different replacement fails. For automated proposals use only final `recommend` decisions on unmarked questions with `review` false. Exclude saved human marks. A model `keep` leaves the text in place and supplies no human verification. Leave held and manual questions for individual review. Pending tracks current marks and selections independently of model decisions.

If no in-scope reading is eligible, cleanup skips the weight digest, vote cache and model. It records an unused backend. Normal option validation and output checks still apply.

## Stop and resume

The local likelihood scorer saves completed comparisons after validating its final reply and exit. Ctrl+C allows up to five seconds for the active comparison and an orderly exit. A forced stop or failed scorer may leave no new scores. Retry without `--fresh` to reuse saved decisions. When a fresh comparison returns no score, the earlier saved score for that question expires after validation. The project and any existing editions stay intact.

On macOS the restricted executable also accepts `--watch-host` before `rip`, `studio reread`, `studio check-held`, `studio clean` or `studio export`. The host gives the process the read end of a dedicated stdin pipe and keeps the only writer open without sending data. Close the writer to request cancellation. Do not inherit it in other children. An input byte, EOF or pipe failure stops work at a checkpoint. A running native call may finish first. Once publication has started, check the destination and receipt even if no reply arrived. A completed reread is a separate project and survives a stopped comparison. Once the host pipe closes, Studio suppresses error text on stderr. Add `--job-errors` to receive a failure code on stdout. Ordinary shell jobs and `studio session` keep their original stdin behavior.

During desk import, reread or clean, press Esc to request a stop. Wait for the current operation to return. Completed projects remain available. Esc after completion keeps the result. During desk export, Esc does not request a stop. Wait for publication to finish. In the CLI, Ctrl+C requests a stop during `rip`, `studio reread`, `studio check-held` and `studio clean`. The desk waits for the Studio worker, then reports finished and remaining imports. A stop during publication may still leave a completed project. Unix also handles termination and hangup signals for these jobs. Reread checks at progress boundaries. Inspect the destination after interruption, including any completed batch projects.

Clean and rereads with `focused`, `missing`, `all` or `--scan-pages` reuse matching work by default and can write caches in the original project. `--fresh` skips reuse of OCR observations or model decisions and saves new ones. `--no-cache` disables caching for the run. Choose only one. Retry with the default settings to reuse completed work. Selective and Structure always run without caches. If the combined reread finished, run `studio clean` on the saved child without `--reread` or `--reader`. Choose an unused edition destination.

Using a bearer token turns off both reads and writes in the model decision cache. Two accounts can see different models at one address. Even with `--fresh`, Studio saves no decisions to this cache. Existing files stay in place. A local OCR pass keeps its own cache setting. The finished edition and its review still contain the results. The CLI reports `decision_cache` for model work and `ocr_cache` for an accompanying reread. In `review.json`, `cache` refers to decisions. Recompute any unauthenticated service results once after upgrading. Earlier service cache entries are ignored.

## Sensitive working copies

A **reading hold** means that an active block, table cell or marker refers to an unsupported word. Inspect its private source page and preserve the old project. Import its `source.pdf` as a new project and compare any edits before carrying them across. A reread also needs a usable unedited transcript. A sensitive-copy override cannot release a hold. Existing exports and raw Markdown remain on disk. Older projects may already classify nonprinting material as embedded OCR. An accepted OCR layer can still differ from the page image. Check sensitive passages against the original.

An authorized service request rechecks the saved revision and bookmarks before each vote, including the source project when cleaning a derived reread. The checks release their locks before sending. They cannot retract text already in flight. A comparison report includes `sensitive_copy` and `sensitive_page_count` so clients can display the disclosure after publication.

`studio inspect` and the session snapshot give `sensitive_pages` and the reasons in `publication_holds`. Inspect one page with `studio inspect PROJECT --page N` to see its `publication_hold`. Check the original privately. Studio holds pages with covered text, redaction annotations, text on a blank preview or a missing or incomplete annotation survey. Older projects may lack the preview check. An empty list cannot certify disclosure safety.

Import and reread reports include the same holds. Treat project transcripts, previews, plans and proposal evidence as private. When verifying an edition with the matching project, `project_publication_holds` reports the project checks separately from integrity. Without that project the field is null.

`studio export` and `studio clean` stop on these projects by default. Use `--sensitive-copy` only to create an internal working copy. This permits model requests during cleaning. The desk defaults to **Back to project**. **Continue with a sensitive working copy** allows one operation. The receipt records `sensitive_copy` and `coverage.sensitive_pages`. Neither changes or removes content. Import, search, local review, preview, edits and raw Markdown remain available and can expose covered text.

## Check ink with a second renderer

`studio audit`, `studio clean` and `studio export` take `--audit-workers 1` (default) or `--audit-workers 2`. The option limits how many pages can render at once during an embedded OCR check. It leaves scan workers, model threads and review decisions alone.

With two or more pages to check and a PDF up to 32 MiB, two renderers can share the work. Each uses a verified copy of the same PDF in memory. A local pipe carries the source to the helper and returns grayscale pixels. The parent measures the ink and reports the pages in order. Larger files and smaller jobs use one renderer. If a worker fails, inspect the error and retry with `--audit-workers 1`.

With `studio clean --audit-workers 2`, Studio can hash the local model and executable while it checks ink. This requires Unix file identity and change times. One worker and service backends keep these steps in sequence. Studio still reads both files in full when a local comparison is needed, even for cached answers. It waits for both checks before using saved scores, starting inference or writing an edition. Keep the model and executable stable throughout the run. On supported systems Studio checks their identities again before launching a local process, saving new scores and exporting. If a file or a bookmark changes, review the changes and retry. Cleanup timing includes the ink check.

A clear ink check means the sampled regions passed the contrast rules. It cannot tell whether OCR missed a word or changed an amount. Compare independent readings with `studio audit --against` and inspect the source. Exit 2 signals a review hold even if the report reader has closed. Failure to deliver an otherwise clear report exits 1.

## Export and check coverage

```sh
./librarian studio export "$p" --output "$work/reviewed"
./librarian studio export "$p" --transcript --text-only --output "$work/index"
```

### Check text decoding before export

A PDF can print correctly while its selectable text contains the Unicode replacement character (`U+FFFD`). `rip` and `studio inspect` report `replacement_character_pages` for the active transcript, including running matter. Export checks the chosen edition. The warning follows the current text and table cells. Removing a block or correcting a reading can clear it. Text behind a hidden block stays out of the list.

Add `--fail-on-replacement` to `studio export` or `studio transcript` to stop before writing the destination when an included block or cell contains `U+FFFD`. This check also catches intentionally printed replacement characters. A wrong letter with an ordinary Unicode value can still pass. The list is independent of `pages_needing_ocr`.

Compare flagged pages against the PDF. To try optical reading on page 2, run `librarian studio reread PROJECT --scan-pages 2 --plan-only`. Then replace `--plan-only` with `-o NEW_PROJECT` to work in a separate copy. Check names, amounts and column order again. The selected page loses its previous text layer, links and outline entries in that copy.

For unattended jobs, add `--fail-on-pending-ocr` to either export command to stop before writing an edition if any image region still needs OCR. Run `studio inspect "$p"` and check `pending_ocr_pages` for the full list. Reread the affected pages and export the resulting project. A clear list says nothing about whether the recognized words are correct.

`export` publishes the current project revision without inference. The default reading copy flows paragraphs and omits running matter. It can join a clipped continuation or place an intervening footnote after the continued passage. Check joins and note placement against the page. These reading adjustments leave saved blocks and source words intact. `--transcript` keeps page markers and running matter and includes current edits. `--text-only` works with either mode and writes just `text.md` and `receipt.json` without image rendering. Studio checks the project revision again before publishing the edition.

Studio renders source crops from the project PDF without reading or writing a disk cache. It keeps one rendered page in memory for successive crops on that page. A single crop on a raster page can use a smaller bitmap when the overlay survey is complete and empty and the map reports no native text, links, rules, fills or drawings. `export --no-cache` drops the page after each crop.

| Edition member | What to check |
| --- | --- |
| `edition.md` | Illustrated Markdown with relative image links. Keep it beside the exported assets. |
| `assets/` | Created for exported pictures. Contains block-named PNGs from PDF crops or staged images. A likely blank image can be omitted from the reading while its PNG remains here. |
| `text.md` | Image-free Markdown. Picture labels and extracted figure words can remain. Check the PDF for content conveyed by images alone. |
| `receipt.json` | Inventory, producer version, source, original map and revision, sequence, edition mode, Markdown digests, image count, `source_crops`, `hyphen_changes`, reading-mode `line_end_hyphens_removed`, likely blank images and `coverage`. |
| `review.json` | Clean only. Questions, votes, dispositions, decisions, backend identity, profile, submitted calls, reuse and the page and reason for each unresolved pair. Older editions may include the full unresolved readings. |
| `changes.patch.json` | Clean only. Proposed project edits. Check for an empty change list before applying. |

`clean` includes recommendations in its separate reading copy. Project text stays unchanged until a transaction is applied. The clean receipt adds `mark_revision`, `base_revision`, `proposed_changes`, `applied_to_project`, `model_page`, `review_blake3` and `patch_blake3`. `plan --edition` and `review --edition` check the source, revision, review digest and question alignment. Any edit, undo or redo changes the revision and invalidates the attached review. Export again after applying approved changes. Keep the original review and receipt together. A digest detects mismatched files within a set and cannot establish who made them.

| Receipt coverage field | Meaning |
| --- | --- |
| `pictures_omitted_from_text` | Picture block IDs in the selected edition scope. Image pixels are absent from `text.md`. |
| `pages_without_text` | Pages without nonblank block or cell text in scope. Picture text counts. Transcript scope includes running matter. This check does not measure how much of the page was transcribed. |
| `unexamined_raster_pages` | Pages with unexamined raster regions, including possible scans behind usable text. |
| `pages_needing_ocr` | Pages with an unread placement that still lacks adequate text. An empty list can coexist with unexamined images. |
| `form_widget_pages`, `signature_field_pages` | Pages with widgets and the subset with identified signature fields. |
| `annotation_pages`, `redaction_annotation_pages` | Pages with non-widget annotations other than links and the subset with redaction annotations. |
| `redaction_word_overlap_pages` | A recorded redaction rectangle intersects a source word box. |
| `incomplete_redaction_check_pages` | The page reached the comparison limit before the word overlap check finished. |
| `incomplete_overlay_pages`, `unexamined_overlay_pages` | The survey was partial or absent, respectively. Presence lists can include findings from a partial survey. |

Treat missing survey data in older projects and missing coverage fields in older receipts as unknown. An incomplete survey can miss items. An empty overlap list cannot establish that the text is safe to disclose.

Compare reading order, tables, figures, names, numbers and line joins with the copied PDF. Check unresolved readings and excluded words separately before distributing an edition.

### Verify an edition

```sh
./librarian studio verify "$work/proof" --project "$p"
./librarian studio verify "$work/proof" --expected-receipt "$digest"
```

Use the project that supplied the final readings. For `clean --reread`, this is the new `.read.librarian` project. Both options work together. Run against an idle, private directory. Keep the exact `receipt_blake3` value from publication separately when later checks must detect replacement of the receipt itself.

`studio verify EDITION` checks the `librarian.edition.v1` inventory, sizes, BLAKE3 digests and coverage references. For a proposal it checks the identities and reconstructs the recorded replacements. With `--project PROJECT` it also checks the PDF, immutable block map digest and active revision and recreates the patch from that project's questions. With `--expected-receipt HEX` it requires the supplied digest to match the receipt bytes. The digest alone cannot prove authenticity. Verification does not rerender the PDF, judge accuracy or call a model.

JSON includes `files` and `bytes` excluding the receipt, `source_blake3`, `base_blake3`, `revision`, `receipt_blake3`, `pinned`, `project_checked`, `proposal`, `proposed_changes` and `marks_current`. The last field is null unless a proposal was checked against a project. A later mark can leave the text revision unchanged and prevent application. An empty proposal is valid. Skip Apply when its count is zero.

Keep the folder contents exact. Extra files including Finder metadata, missing members and symbolic links cause failure. Limits are 100,000 files, 512 MiB per member, 32 GiB in all, a 64 MiB receipt, a 128 MiB review and a 16 MiB patch. Older editions without the inventory need a fresh export for verification. Keep earlier editions for reference.
