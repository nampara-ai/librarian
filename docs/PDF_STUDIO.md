# PDF Studio for offline operators and editor integrations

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

For one PDF, omitting `--output` replaces the filename extension with `.librarian` beside the input. `--ocr off` is the default. It retains the PDF text layer, including embedded OCR. A scan may appear only as a picture. `--ocr missing` reads raster placements without adequate words. `--ocr all` also reads placements with text and can produce competing readings. On pages without raster regions both modes can recover severe font mapping damage. They give no guarantee of a new transcription of each page.

Choose a local reader with `--reader` when OCR is enabled. On macOS, `vision` uses the sibling Apple Vision worker with English language correction. `vision-detect` lets the system choose the recognition language. `vision-fast` uses its fast English mode without language correction. In restricted Studio on macOS, `auto` requires the sibling Vision worker. A missing worker stops recognition. Restricted Studio disables Tesseract. The full CLI can also use `paddle` with installed assets or `tesseract` with English data. Use `studio doctor` to inspect the actual `auto_order` and installation before selecting a reader.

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

Pass `--json --job-errors` before a single PDF `rip` or `studio doctor`, `image`, `recover`, `reread`, `check-held`, `check-numbers`, `clean`, `verify` or `export` to request a short failure code. The flag leaves normal results unchanged.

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

### Private recovery from visible pages

**Optional recovery during import.** For local review, try `librarian --json rip packet.pdf -o packet.librarian --recover-on-failure`. A failed check of covered text or a reading without visible support can start a private OCR pass on the same PDF snapshot. By default this uses the available local reader. To choose one, add `--reader`. With `--ocr off`, this choice applies only to recovery. The original PDF stays untouched.

The failed job **still fails**. Recovery never makes an editable project, approves a transcript, edits another import or counts as a completed job. Look under `failed[i].recovery`. If `status` is `saved`, inspect the new sibling folder (here `packet.librarian.private-recovery`) and its `recovery.json`. Its `totals` include every physical page. Even if all pages have words, compare the print before using any of them. Choose a restricted local folder before starting the import. The temporary PDF and any recovered text are sensitive. On Windows the output inherits access from its parent. Private review is a publication status and supplies no encryption or separate Windows access controls. If `status` is `saved_unconfirmed`, check the folder and its durability before retrying. A secondary failure reports `failed` and a short `code`. An absent recovery entry means no attempt was made.

For a folder, apply the same option to the normal folder command. Processing stays serial between PDFs. A separate `recover` phase can appear on the progress stream. With `--progress`, the final failure summary and private review receipts go to stdout even without `--json`. Drain both streams. If a redirected progress write stalls for ten seconds, the command can stop reporting progress and finalize the failure on stdout. A write already in progress may still reach the consumer. Folder imports need plain output directories. On Unix, a single explicit import with recovery can resolve a directory alias before it starts. Check the physical path in the receipt. The project name itself is never resolved through a link. A `destination` failure can also mean the path is reserved by another input or already occupied. Unrelated errors, existing projects, cancelled reads and failed publications do not request OCR. No existing folder is replaced or silently accepted. If a recovery folder already exists, choose a new destination or inspect the previous evidence separately. The overall exit code remains 1 for a failed job and 130 on interruption. With `--json --job-errors`, pass a single PDF. If recovery ran, the failure object on stdout can include `recovery` with a status and either counts (`totals`) or a short failure `code`. It omits paths, diagnostics and recovered text. The original error code and page, when known, describe the failed import. Interruption and progress errors take precedence and omit the receipt. If an ordinary single import with OCR off fails the visibility check, the job error can carry `private_ocr_retry: true`. This only suggests a separate opt-in attempt. No recovery has run.

When a PDF fails coverage checks, compare the print in a separate folder. For example, run `librarian studio recover source.pdf -o private-check --page 7 --page 8 --progress`. Omit the page options to read the whole file. `-o` and `--output` name a new folder. Use `--reader auto` (default), `paddle`, `tesseract` (full terminal only) or `vision`, `vision-detect`, `vision-fast` on macOS. `--progress` emits page numbers and counters to stderr. The full terminal command also accepts `--reader tesseract --ocr-language mar+eng` with installed language packs.

The reader uses the full PDFium page on a white background. The command ignores the PDF text layer, keeps the default view and uses local OCR. It holds uncertain surveys, redaction annotations, unsupported overlays and XFA forms. A white rendering records only what the renderer produced. Pages with visible marks but no recognized words have a separate status.

With Paddle, if the first search finds zero text regions and a closer look is possible, the reader makes one more search on the same pixels. It keeps the same masks and limits the longer detector side to 2,048 pixels. This does not retry rejected readings. The optional `after_empty_detection` record gives both detector sizes and the number of proposals on the second search (null for an interrupted search). These proposals can be paper marks. Any words found this way are `partial` fragments for visual review, even without form areas. `empty_retries` counts attempts and `retry_fragments` counts the subset that produced partial readings. Neither adds to the page total.

For an AcroForm page, the reader may return a `partial` reading outside form areas. It covers every widget rectangle with a margin before OCR, even hidden widgets. The remaining pixels must agree between the display and print views. Ambiguous positions, missing appearances that change those pixels, too many fields or no readable words outside the fields cause a hold. Words touching a covered area are omitted. This can also hide ordinary print. The Markdown lists individual words at their positions. Do not combine them into claims, names, totals or sentences without checking the original. The word evidence lists omitted rectangles in `omissions`. Never use this to certify a redaction or to recover field values.

Start with `REVIEW.txt` for a list of physical pages, readings, omissions and holds. It contains no PDF or OCR text. Earlier folders can lack the index. Open `recovery.json` for the complete record. For each recognized page, compare its `page-000007.md` and `page-000007.words.json` (example for page 7) with the original. Boxes use points from the top left of the displayed page. Optional confidence comes from the reader. Each output member has a byte count and BLAKE3 digest. Page text and word evidence share a 4 MiB limit per page and 128 MiB across the job. Use `studio recover-schema` for the manifest, evidence and summary schemas. A nonzero `rejected_strips` count records rejected detector proposals. It can include non-text marks. A null count means the detector did not report this evidence.

During private recovery, Paddle can look again when its first search found no text regions and the same page pixels allow a closer view. The page record then includes `after_empty_detection` with both detector sizes. A null proposal count means the closer search did not finish. Any words from this retry are fragments for inspection, even on a page with no form fields. The totals `empty_retries` and `retry_fragments` count the attempts and the partial pages they produced. They are subsets of `requested` and `partial`. Do not add them to the page count.

On a failure at the `accounting` stage, inspect the optional `accounting` record. A word index starts at zero. A box outside the page can explain why a reading was withheld. The diagnostic supplies no word text. A failed or held page must remain distinct from a white render and a search that returned no text.

Recovery accepts up to 65,536 physical pages. The hidden `.librarian-private-recovery` marker keeps these folders out of recursive import, batch ripping and parsing. Keep the folder outside bulk input trees. An explicitly selected file is still readable. Standard output contains counts and a review flag. Exit 2 means at least one requested page returned only fragments or no reading. The summary counts partial pages separately from recognized pages. A reader startup failure records `reader_unavailable` and suppresses further startup attempts in this run. A failure on a page after startup allows another attempt on the next page. The manifest distinguishes skipped pages, white renderings, OCR with no text, holds and failures. Use a new output folder for each run. Even on exit 0, keep the folder private and compare with the original. Different PDF viewers can show different layers. This command cannot certify redaction, approve an export or clear a hold on any project.

## Inspect original form fields

~~~sh
./librarian studio forms-schema > "$work/form-schema.json"
./librarian studio forms "$p" > "$work/fields.json"
./librarian studio forms "$p" --page 1 --revision "$revision" --captions > "$work/captions.json"
./librarian studio forms "$p" --page 1 --revision "$revision" --include-values > "$work/private-fields.json"
~~~

For the last command set `revision` to the current `version.revision` from `studio inspect`. The revision check is optional. A mismatch aborts. Use the PDF page number starting at 1. Store the output in a private directory. It may contain sensitive text. The value report reads the original PDF even after edits to the reading copy.

The JSON report `librarian.forms.v1` binds the inventory to the original source digest, base map and revision. A widget's address is its PDF page and zero-based annotation index. Link annotations count toward the index. Rectangles use top-left display coordinates in points. A missing rectangle has no trustworthy location. A widget is one occurrence. Several widgets can share a field.

**Printed captions.** `studio forms PROJECT --page N --captions` adds tentative links between original text or choice controls and isolated printed labels. `caption_hint.word_indices` refers to zero-based words in that page of the original `blocks.json` input, bound to `base_blake3`. `placement` describes the label relative to the control. The default report keeps `librarian.forms.v1` and its two placements, `left` and `above`. Add `--schema-version 2` to `studio forms` and `studio forms-schema` for `librarian.forms.v2`, which also supports `below`. Check the report’s `schema` before processing hints. The original validator accepts any version string. Both readers check all three positions for competing labels. Choosing a version never enables `--captions` or `--include-values`. A `below` hint requires a centered caption beneath an isolated horizontal line in the page layout that fits the blank. A line in the layout can be faint or broken on the rendered page. A caption between two controls can belong to either, and a heading over stacked fields can apply to the whole column. Studio withholds ambiguous hints. `caption_status` reports whether the page was inspected. An inspected page may yield no links. A split label or a nearby checkbox or radio option can make a link ambiguous. Crowded, covered or unsupported material can also prevent a link. The report never adds fields to ordinary tables or edits printed text. Stored values still require a separate `--include-values` flag. Check each link against the original page.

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
| Inspect findings | Choose a reason, then a location. The reason counts findings. A location shows the count for that check. A visible block opens by ID. A location tied to a single word in one visible block shows its zero-based source page word number. For a disputed reading this is the linked word. In a table, the editor focuses the current cell when exactly one cell owns the word and that cell contains text. To see individual readings in the selected block, press **w**. This shows the captured words before edits, their original page positions in points and any linked alternatives. Choose one to locate it. Shared or missing destinations stay at page level. A choice does not change or accept a reading. **Page only** opens the page with no block selected, for a page check or a hidden block without a unique target. OCR conflicts can span locations. Each disputed word counts once at the visible block for its linked source word or at page level if ownership is unclear. Press `p` to save a page PNG. Esc from locations returns to reasons. Opening a finding leaves review marks unchanged. A page can contain transcription errors with no structural findings. |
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

When a printed table omits part of a dividing line, Studio checks the figures against the column headings. A single year can also span two distinct named measures when the PDF paints separate rows and both columns carry figures together. A section label can occupy its own row with both amounts blank. An empty period stays empty. You can edit the resulting cells individually and compare them with the page.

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

**Checking edited table references.** A raised note next to a date can look like part of the year in plain text. The editor stores the literal text. Export can preserve a measured suffix if the complete source word, its position in the table and its printed mark still agree. Retyping that word, even identically, removes this evidence. Compare the Markdown and the original PDF on the pages in `uncertain_reference_pages`. Check `studio inspect` for the transcript, or the export response and `receipt.json` under `coverage` for the selected edition. Pass `--fail-on-uncertain-reference` to `studio export` to stop before publication. This check covers edited table cells with recorded positions. It cannot discover markers absent from the extraction or decide whether a note applies to a revised value. Earlier receipts may omit this check.

In the Mac editor, retyping a cell exactly can leave the original grid on screen. This preserves the printed cell positions when all edits match the original text and the table is in its original place. The edit still counts in history. A raised digit visible in the PDF can still need a reference check in the export.

To locate the cells, use `studio inspect PROJECT --page N --revision TOKEN`. The optional `table_reference_checks` object maps each affected table ID on that page to a `scope`. For `cells`, the `cells` array lists zero-based [row, column] pairs at their physical top-left addresses. For `table`, compare the whole table because a precise address or the original history is unavailable. This includes running material in the transcript. Reopen the page after any change. In Blocks, press `t` to select a visible table or cell on this page. The interface counts rows and columns from one. Selecting a cell leaves the warning in place.

**Restore one edited cell.** To undo a cell correction without losing later changes elsewhere, open the table and choose **Restore original cell**. Enter the one-based row and column of its top-left corner. Compare the current and first extracted readings. Confirming restores the entire cell, including any measured raised or lowered digits. Even identical text can have different formatting. The first extraction can contain mistakes. Check it against the PDF. In Mac Studio, choose **Check reference** and **Compare with PDF…**. When available, the comparison shows the PDF at the original word locations above the two readings. Choose **Cancel** to keep the edit or **Restore cell** to replace it.

To do the same from a patch, start with a fresh `studio template PROJECT`. Use a change such as `{"op":"restore_cell","id":"p1-e2","row":3,"col":0,"before":"current cell text"}`. Use the real table ID and exact current text. Patch addresses start at zero. This action accepts no replacement text or style. It requires an edited cell whose first reading can be recovered from the active journal. It preserves unrelated edits and can itself be undone. Applying the patch creates a new revision and clears Redo. Older binaries cannot replay this operation. Keep a compatible reader with the project.

**Checking earlier edits.** An older edit may have changed a struck, underlined or highlighted passage without recording precisely which letters survived. Studio preserves the saved reading. The desk points to affected pages before export. Check `legacy_mark_pages` in `studio inspect` for the transcript, or in `studio export` and receipt coverage for the chosen edition. `studio export --fail-on-legacy-marks` stops before writing. The advisory follows the active edit history, including table cells. Compare those pages with the PDF. Undo an uncertain change and reapply the selection in the current editor to record exact ranges.

**Editing marked text.** The terminal and Mac editors record which letters survive a change. A JSON patch for `text` or `cell` needs an `edits` array whenever the current paragraph or cell contains a printed underline, strikeout, highlight, bold span, italic span, superscript or subscript. A block's overall heading weight alone does not require ranges. Selecting the first of two identical letters can leave a different style than selecting the second. Include the selection even when `before` and `after` are identical. To leave a reading untouched, omit that change. Earlier journal entries retain their original behavior.

Use 1 to 16,384 ordered replacements. For each replacement, `start` and `end` are UTF-8 byte offsets in `before`. The field `new_end` gives the end in `after`. Both ends are exclusive. The new start follows the unchanged bytes since the previous replacement. Every offset must be a character boundary. Ranges cannot overlap. A replacement must delete or insert at least one byte. Retyping identical letters removes the original marks from those letters. To keep the marks, undo the replacement. In edited passages and cells, an unmarked space between two marked letters also interrupts the mark in the exported Markdown. All bytes between replacements and after the last one must match.

**Verifying saved decisions.** Both standalone verification and project replay check a decision against its recorded manual review requirement, bookmark and any held or skipped comparison. A later change to a live bookmark does not rewrite that history. A matching exported pair alone cannot prove that its questions came from the current project or that a model read the page correctly.

**Checking a proposed correction.** When you accept a reading, Studio records the exact letters you selected, even in plain text. This keeps the other occurrences of the same word tied to their own places on the page. New AI proposals list every changed block in `review.json` under `range_blocks`. Both the receipt and the review set `selection_scope` to `all`. The receipt also sets `review_ranges` to true. For an earlier review without a scope, project verification reconstructs the original selection rules for underline, strikeout and highlight. Verification compares the list with the patch and checks each recorded replacement against the review. With the project open, Studio uses the same source plan to validate the saved questions and rebuild the proposed edits. After checking the files, Studio rechecks the edit journal and reads any review bookmarks under a shared project lock. A changed journal requires a fresh verification. New bookmarks affect the reported review status without rewriting earlier decisions. Only older pairs without either field can use the old range-free comparison. Keep the original receipt digest separately to detect replacement of an entire edition. In Mac Studio, click or focus the receipt digest to select all 64 characters, then press **Command-C**.

**Splitting after a correction.** The source PDF can print the same phrase twice. Removing one copy and pasting another can restore the spelling while moving the surviving words. Studio checks which original letters remain before it assigns word boxes to a new paragraph. If that link is uncertain, undo the correction and split first. The original journal stays readable.

**Checking individual words in multilingual scans.** When an entire specialist reading is unsafe, the reader can still corroborate individual weak words at their original positions. The language must have independent support on the page. Two scales must agree on the complete word. A trailing comma or sentence mark must also match the original exactly. When a Bengali reader includes extra space above or below a word, the reader can check the ink in both regions. Ambiguous boxes, digits, signs and conflicting punctuation stay outside this word repair. Inspect the printed source for important values.

**Damaged typefaces in multilingual Parse.** For a text page dominated by one failed left-to-right font mapping, the reader can select an installed Tesseract language using the printed script and the original word positions. The specialist uses the same page mapping as explicitly selected OCR. A second damaged typeface can contribute individual words if its own script and positions agree. Low-confidence or ambiguous matches keep the source text. This choice requires coverage of the damaged boxes and matching digits at the same positions. An encoded suffix can hide a decimal point or a percent sign. A change to such a reading requires a second observation at another scale. A fraction glyph repeated inside several different strings on the failed typeface can be a letter code. Inspect those substitutions too. This is a consistency check. Both reads can be wrong. If a check fails, ordinary page recovery remains available. Use the layout JSON to inspect excluded text and compare every value, sign and unit with the PDF.

**Related languages on mixed pages.** When two typefaces use different scripts, one script can have several installed language packs. Multilingual Parse can try one additional reading. It must reproduce every accepted word at the same position on both typefaces. It can supply a confident word only at a weak, uniquely matched position on the affected typeface. The source and both proposals must be free of numbers at that position.

**Select OCR packs for a batch.** Use `librarian parse report.pdf --ocr=tesseract --ocr-language mar+kan+eng --json` to choose installed Tesseract packs in priority order, even with the bundled reader installed. Omit the language list to use `processing.ocr_language`. In Parse, choose Local OCR → Tesseract and enter the names joined with `+`. The command checks installed packs before parsing and reports missing data without switching readers. Check `ocr_language` in the per-file JSON and `engines` for actual page counts. System packs can change, so a repeat with this reader processes the file again. Use a separate destination when comparing modes.

**Choose installed languages.** In the full command, try `librarian rip report.pdf --ocr missing --reader tesseract --ocr-language mar+eng` with Marathi and English data installed locally. Use exact names from `tesseract --list-langs`, in priority order, joined with `+` (up to 64 ASCII bytes). Tesseract defaults to English. Studio's terminal reader menu also lists local packs. The optional flag works on rereads, transcripts, checks of held readings and cleanup with a reread. Each Studio session checks a fresh local inventory and passes the exact selection to the reader. Missing packs and reported language loading failures stop the optical pass. Page receipts record the requested pack names when that reader ran. They cannot establish which dictionary contributed a word. A project cannot choose an executable on your behalf. Supply the reader and packs again for a later run. The restricted package does not run system Tesseract.

**Native amounts.** A damaged font can still contain legible numbers. Studio keeps numbers with attached asterisks or brackets and ASCII digits with attached currency codes or unit letters during a mapping read. It also keeps a partially lost number when the remaining text contains digits and only numeric separators, signs or reference marks. Check the original whenever the remaining symbols are ambiguous.

**Read attempts and retained text.** On import and transcript creation, `mapping_retained` lists the one-based pages where the local reader attempted to recover damaged font mappings and the result did not meet the coverage check. The import omits the list when empty. These attempts do not create a page reader entry or count as accepted pages in `local_ocr_pages`. The job can still report the reader it ran. A reread counts new conflicts separately and reserves all four OCR type styles when it needs to recover a damaged mapping.

**Recover damaged text in Studio.** The default `rip --ocr off` keeps the text layer. When you choose `--ocr missing` or `--ocr all`, a page without raster placements can also receive a local optical read if a failed font mapping affects at least eight words and two thirds of its visible words. The mapping must also fail on this page. Whole-page recovery protects numeric tokens, signs and existing glyph evidence. A failed font can produce plausible digits or mix them with capital letters and colons. On a page already selected for recovery, the replacement must be an actual OCR number of the same length in a unique matching position with at least 90% confidence. For two or more plain digits each character needs support from three different source strings on other lines. A mixed token, isolated digit or number with a thousands comma needs four such lines, clear space on both sides and an actual digit disagreement. A single digit needs at least 98% confidence. The comma must already appear in the OCR and match the measured marks. For a grouped figure the inspector also checks three other rows in the column and holds the figure if it sees a competing decimal. These rules cannot add a sign or turn an OCR period into a comma. The original word stays at the position given by `digit_source` on the OCR word. This can raise the final `mapping_displaced` count above the initial `mapping_words`. The table inspector checks the support again. A `digit_mapping` hold keeps the amount out of figures unless the table and its witnesses support a separate `optical_check`. Even then, it stays out of totals. No additional OCR pass is required. The reader must support at least four fifths of displaced source boxes. A reading must align to one original, and the union of confident reading intervals must cover at least 65% of that original’s width. An empty heading retry needs 80% width coverage. These geometry checks cannot verify spelling. In Blocks, the header reports displaced words and coverage gaps. Use `librarian studio inspect PROJECT --page N --words` to see `optical_recovery` after replacement. `coverage.missing` and `coverage.weak` identify original word positions in the page array, starting at zero. A null `coverage` means measurement was unavailable. No edit or publication decision follows from those lists. Otherwise the original reading stays in place. The map retains the original boxes even on successful recovery. After a raw import, `studio reread` in `missing` or `all` mode can perform the same recovery on an unedited page without placements or publication holds. Look for `mapping_words` in the page plan. In the child report, `mapping_displaced` counts native word positions kept underneath the new reading, `mapping_recovered` lists accepted pages and `mapping_retained` lists attempts that kept the original text. Focused line checks and full scans stay separate. Check the page against the PDF before quoting it. Use `--ocr scan` to explicitly ignore the embedded text on every page.

**Empty column headings.** During whole-page OCR for a damaged text mapping, Librarian may read up to four empty headings again. The table needs drawn cell borders and aligned records on painted rows. Each new word must fit damaged source text, and the words together must cover the original spans. The retry accepts letters and spaces only. It leaves occupied cells and body values alone. The raw words carry `reread`, the original boxes stay available, and the page still needs source review.

**Damaged table text.** On a page routed for additional processing, a native table or its headers can show substantial glyph loss. Records keeps the cells, words and column paths for review and adds `unreadable_table_encoding`. It withholds normalized figures, price claims and arithmetic checks for that table. A separate raised footnote cannot reopen a held amount. A damaged font can produce plausible digits by accident. Inspect the original or reread it optically before relying on a value.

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

**Raised notes beside short amounts.** When two longer amounts in the same column show the same measured superscript, the reader can restore a matching raised note beside a short integer. It checks the original baselines, fonts, column alignment and intervening rules. The cell keeps both printed tokens, and the separate record reader still checks ownership and signs before offering a figure.

**Quoted unit notes.** On positioned native PDF tables with a measured header, records can carry a separate `printed_unit` (for example, `[$ millions]`). It quotes a centered line between a table caption and the grid, with the page, both adjacent text IDs, box and word indices. The reader rechecks the complete line against positioned words and skips struck notes, differing baselines or competing lines in the gap. A note is a reference for inspection. It never rescales an amount, supplies a missing column label or assigns a unit to every row. A table drawing on a continuation unit source keeps that separate source alone.

**Printed rows under a ruled heading.** When a printer tiles the background, only the outer borders and complete row coverage count. Interior tile seams cannot set or veto a column boundary. A heading can mark columns even where their lines stop above the records. If contiguous backgrounds establish each row and amounts repeatedly line up under each column, the reader keeps the heading, row labels and values in one table. An empty heading with undecodable source words stays empty. A doubtful OCR fragment covering several value positions remains one observation across those positions. Two pieces of an OCR number split at a grouping comma may share a cell. The reader can close the space in a plain body cell only for consecutive OCR words on one line with matching type and no competing marks, links, fields or dividers. Both source positions remain available. A slightly overwide OCR box may stay in its column when it covers a single undecodable native box inside that cell and touches no other word. Its center must lie inside the native box. For a one- or two-digit value with unusually wide padding, the character counts must also agree. Both exceptions preserve the original words and supply no evidence for column alignment. Inspect such rows against the original page. The parser does not reconstruct missing amounts.

**Check numbers in Desk.** In **Inspect and edit blocks**, press `d`. Choose one flagged number or the current batch, then choose a local reader. Desk opens the comparison as soon as the reader finishes. Each row shows the saved reading, then the 200 and 400 dpi readings. Press Enter on a result to select its source block. If exactly one nonempty table cell owns that word, Desk shows the row and column and starts **Correct cell** there. Repeated values in other cells do not affect the selection. Esc returns to the list or requests a stop during reading. The check never applies corrections.

**Coverage after recovery.** Inspect and export report `recovery_pages` in addition to unread images. Review `missing` when original word boxes lack enough optical coverage, `weak` when coverage depends on low-confidence readings, and `unmeasured` when the overview could not evaluate a page. A single page can have different missing and weak positions. Page inspection has its own work limit and lists original word slots in `optical_recovery`. The export receipt records these groups under `coverage`. A match in position cannot establish spelling or sign.

**Review damaged PDF lettering.** Missing and All can use OCR to replace damaged native lettering in the new project. In Studio on Mac, inspect the proposed pages and word count before saving a reread or continuing to Clean with either mode. A completed Reread separates pages that used replacements from pages that kept the originals. The number of displaced words excludes whole-page scans. Compare replacements with the PDF before relying on the copy.

**Comparing the same ink.** Each local reading reports `aligned` and, for a single upright numeric observation, its `token_bbox` in page points. The crop follows the scanned ink even when OCR adjusted the baseline for layout. A neighboring standalone sign inside the margin can make the crop ambiguous. The comparison requires both readings to overlap the selected word. Review larger groups and accounting parentheses against the whole page.

**Selecting an amount.** On ordinary and scan-only PDF projects the desk shows the actual reader with the two crops. Returning to the block clears the previous search selection, even on the same page. Studio checks the source, project and revision again when you select a result. Saving an edit still requires a separate action. Both crops use one reader. Agreement alone cannot verify a value or its sign.

**Check numbers against the print.** Run `studio check-numbers PROJECT --page 3 --plan-only` to list up to 32 low-confidence OCR numbers and number-shaped native words from a font with substantial missing glyphs on the same page, in original word order. The list focuses on tokens that can survive a whole-page OCR pass. Other damaged strings containing digits remain available by explicit word position. The plan starts no reader. Omit `--plan-only` for the local comparison. Page numbers start at one. Word positions start at zero. Pass the returned `next_word` to `--from-word N` for the next batch. Alternatively, repeat `--word N` for up to 32 distinct OCR words containing digits, even at high confidence, or flagged native numbers. A successful OCR pass can leave earlier native digits in place. The check includes the original undecodable words in its assessment of the font and only offers live numbers. It also works on older projects without rewriting their saved findings. Use `--revision TOKEN` to bind the positions to a saved revision. Only visible, unedited blocks or cells qualify. After a cell correction, the other cells remain available. If a legacy edit has no cell history, the entire table stays out of the plan. Pages with a publication hold are unavailable.

The command compares each token with separate 200 and 400 dpi crops of the source PDF. For JPEG 2000 scans a narrow window can cause PDFium to discard fine detail. Librarian expands the render window to preserve the page's sampling level, then keeps only the requested crop. If the required window exceeds the pixel limit or the page's image inventory cannot be checked within budget, the comparison stays unavailable. With an explicit Tesseract reader, it can read up to four crops from one page together. Each resolution runs in a fresh process. The reader checks frame count, order and dimensions, including frames with no words. Uniform crops have no visible glyph and are skipped before OCR. A missing scale leaves the comparison unavailable. Select one number at a time if your Tesseract build lacks TIFF support. It checks a word, including any sign inside it. A sign or footnote in another position needs separate inspection. Use `--reader` to choose the local reader. The full command supports `--reader tesseract --ocr-language eng` with installed packs. Use `--progress` for JSON progress on standard error. The `librarian.number_check.v1` report omits text unless you request `--include-reading`. Treat that output as private. A plan accepts none of the reader, progress or text options.

Each check specifies its `origin`. Native checks report `null` for `confidence` because the PDF text layer gives no assurance that its character mapping is correct. `matches_ocr` and `matches_native` mean both readings match the respective saved token. `different` means the two readings agree with each other and differ from the saved text. `disagreement` means that the readings differ. A split or absent result is `inconclusive`. Review `crowded` and `unavailable` positions on the original page. The same reader can repeat an error. An aligned reading that starts with a digit and contains only ASCII digits, commas or periods gets `possible_missing_sign: true` if the target image shows a separate horizontal mark before taller ink near its vertical middle. The field is omitted otherwise. Desk shows **Check sign**. Even matching readings stay inconclusive if either view triggers this warning. Disagreeing readings still disagree. Touching, faint or clipped marks may go undetected, and an unrelated stroke can trigger a warning. Inspect the original before deciding. No sign is inferred or added. No status certifies an amount. The comparison uses no AI edition or OCR cache and makes no changes to the project.

**Suspect font mappings.** Some PDFs encode whole passages as ordinary Latin letters and punctuation that bear little relation to the print. The raw parser checks repeated punctuation inside words together with unusual vowel patterns in the same font. A second signal checks for long runs dominated by Latin-1 letters such as `Ü` with unusually many distinct accented capitals across words. Studio requires evidence on the individual page and in the document before attempting optical recovery. It never identifies broken text by font name or language alone. A substantial match sends the page to the `ocr` route. Studio records one `suspect_encoding` finding per affected page with the original word positions. The warning alone changes no words and starts no reader. Compare the print or use `parse --ocr` with the appropriate language installed. Reread text still requires review.

**Measured mathematical symbols.** Some Computer Modern and AMS fonts have ambiguous text mappings. For a single exposed glyph the reader checks the embedded subset inventory, all four [font coordinates](https://ctan.org/tex-archive/fonts/amsfonts/afm) and opaque dark ink. Explicit subset tags must agree. The reader checks the open side of a membership sign and the diagonal arms of an asterisk. Of the double-struck capitals, only ℝ has a shape check. It requires separate stems, a bowl and a leg. Other capitals keep their original text. A straight stem fails the membership check. A competing capital with the same measurements blocks substitution. A confirmed `math_sign` records the original scalar, character index, recovered value, geometry and embedded font digest. Use the Studio finding to check the source. The reader attempts at most eight inspections per page and 64 per document. Hidden, scripted, revision-marked and overlapping words keep their original readings.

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

**Wrapped descriptions in native tables.** A description may start beside its amounts or end beside them. Librarian compares adjacent records and their printed baselines, indentation, links and dividers before it moves a complete line. A label split across two rows can rejoin its values when nearby records confirm the same alignment. Check the first and last entries and any heading above a group. A parent label or a note can resemble a continuation. Select the original words to verify which amounts belong together.

**Printed table headings.** The reader checks where the printed dividers start and stop. A section label can span a closed band. A range can span smaller fields when both printed endpoints and the surrounding rows agree. A gap before a unit can stay inside a centered value. Inspect the PDF before using the inferred cells. The original word positions remain available.

**Trace a selection across revisions.** Use `librarian studio trace-span PROJECT --revision REV --page PAGE --block ID --start A --end B` with the revision and text from `studio inspect`. Select complete words. Count UTF-8 bytes from zero in the block or, with `--row R --col C`, the physical cell. B is exclusive. The page is one-based. Row, column and word indices start at zero. The JSON session supports the same fields in the single-project `trace_span` action under `at`.

Add `--against OTHER --against-revision TOKEN` on the command line to follow the selection into another saved project for the same source PDF. Both revisions must match. The reader checks the page transform, original word slots, readings, origins and boxes. It replays all text in each affected block or cell and rejects ambiguous owners. `selections` follows the requested word order and can split across new blocks. Check `edited` even if all the text matches. A location can match a retyped passage. This report grants no edit rights and carries no earlier approval forward.

The `librarian-span-v1` report includes original word boxes in display points and a BLAKE3 digest of the page’s text-only Reading Markdown. `reading_bodies` locates whole emitted groups in that page. `reading_bytes` locates the exact half-open interval in that page, including escapes. The interval can have a different length from the original. The renderer tracks source offsets through joined paragraphs, list labels, headings and compact contents rows. If it cannot reproduce the entire body and both endpoints, the field stays null. In a session, use `markdown` for the same revision and page with `include_ranges` set to true. Check the digest before slicing. Keep page offsets separate from file offsets. The trace rechecks the saved history, block map and source before returning, including on a session read. Use `trace-cell` for financial evidence and holds.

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

`--mode missing` selects unread placements needing text. The default `focused` adds suspect text crops to check existing word positions. `all` selects every unread placement. Both `focused` and `all` can probe list markers. After a heading, the reader can use an earlier aligned margin to decide where to look. A list still needs matching printed squares. When a line wraps on a tilted scan, check the last words of the item against the page. Check `protected` for pages skipped because of edit history.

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

In `studio review`, press `r` to browse repeated changes in the current filter. Select a pair, then a location. Each location keeps its question number, context and review state. Use the arrow keys to move between matches, `p` to save the source page and `m` to return to the filter. Opening the list does not select an edit. From a question, use `v` to view the print, then `c` to see more of the printed line. The bar above the image marks the width of the original words. Press `c` again for the close view. Switching views resets zoom and leaves decisions untouched.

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

**Line numbers in the margin.** A gap in a transcript can interrupt the printed sequence. Before joining the two parts, Librarian checks the surrounding text and table lines again. Each accepted number keeps one link to its original word on the page. Short replies and names can look like table rows. On fixed-pitch sheets with confirmed line numbers, repeated inset speaker names help separate turns. A number can also be stored beside each spoken line. When a font lacks a fixed-pitch flag, the reader checks line identities and measured character widths. A long answer can continue across consecutive sheets on the same grid. Two complete speaker labels inside a suspected borderless table help distinguish a short exchange from table cells. The reader checks printed caption dividers and can return a detached word to a contents entry when both columns match the numbered rows. A centered heading can span several printed rows and still occupy one Markdown heading. Paragraphs starting with a year and period or literal dash keep that punctuation in Markdown readers. A short, aligned US address ending with a complete parenthesized telephone number keeps its printed line breaks in one paragraph. Printed form fields, tag examples and operators stay visible when a Markdown reader interprets the document. Code spans choose a longer delimiter when the printed code contains backticks. Studio escapes printed table cells once, before it adds inline styles and local image links. A bracket column with a docket beside each group can keep related cases together. An unnumbered cover can use the same structure when every word in each printed row matches the following caption. Each page keeps its own words. The text retains the printed line breaks. On short pages between a caption and the opening speakers, hanging indents can separate participants and contents entries. A page number outside the column does not extend the sequence. A lower first page number needs three matching numbers in the next three headers. A full telephone number with a parenthesized area code stays in the text. The Markdown export escapes printed separators, including a single dash or a short interruption at the end of a turn. This keeps a reader from treating them as a heading underline. On an unruled page with a separate column of native numbers, the reader can also use two nearby pages that independently confirm the spacing and sequence.

**Reading index margins.** On a two-column index with aligned locators, the reader keeps short instructions above the page labels unless a marginal folio and optional centered title support a running header. Only an isolated label next to the opening initial is set aside there. An ambiguous digit in the gutter can make the reader decline this layout. Small outlying marks keep their source slots. A heading, label or page reference still needs a source check before use.

**Small print below an index.** A slanted line can leave short digits on a separate baseline. Studio checks adjacent word boxes before combining a detached imprint. If the boxes overlap horizontally or sit on separate lines, it keeps the original rows in vertical order.

**Index entries and headings.** In the section navigator, a later index entry alone cannot promote a single lowercase token in ordinary native body text to a heading. This keeps short words between examples and named command results under their actual section. Earlier contents, distinct typography, numbered sections, scans and author bookmarks retain their own evidence.

**Find headings.** `studio sections PROJECT --query "menu commands"` filters the current heading titles before pagination. Matching lowercases the text and collapses whitespace. The phrase must contain a nonspace character. The session `sections` action accepts the same optional `query`. Do not combine it with `at`. The one-based `ordinal` of a heading refers to the unfiltered list for this revision. It stays the same in a filtered list and in an enclosing path. A new revision can change it. Use the block ID and revision to jump.

**Printed digits in the terminal.** Read block shows measured superscript and subscript digits in text, individual cells and a matching table overview. When the two marks conflict the original digit stays visible. Search, editing and saved text use the original characters. Editing a cell shows its plain digits, including footnotes.

**Edits near raised notes.** The Mac editor warns when an exact selection cuts through a raised or lowered span in the saved reading. Retyped letters lose the original marks even if the digits look the same. Use Undo to recover them. For a measured raised suffix within a native table word, the Markdown exports can preserve that suffix after edits elsewhere in the cell. The original letters must survive the recorded edits and form a separate word in the final reading. After a save, Undo or Redo, the Mac app uses the matching project snapshot to update the export warning. If that check is unavailable, export stops on an uncertain reference. This check also requires the original grid, a matching style range and a source word without a link. A replacement of that word, missing ranges or an uncertain match prevents the export from attaching the note to edited text. Always check the saved reading against the original page and both exports.

**Saved reading in the Mac inspector.** For a block or selected cell with measured superscripts or subscripts, the inspector shows the saved reading above the plain editor. The reading stays at the saved revision while you type. The read-only overview can raise or lower digits when the cell text and separators match it exactly. Select a cell to check the position of a reference. If the inspector cannot show the range, check the original page. The block list and the approximate page preview can show decimal digits raised or lowered. None of these displays change the stored text or the position used to select it.

**Section navigator.** In the Mac app, ⌘J opens Sections. Type part of a heading, press Return or ↓ to focus a result, then press Return to jump to its block. The page number is the PDF page. The path above the list follows the selection or the first visible block on the page. Choose a parent to jump up. Edited titles carry a green dot. The path and results use saved changes in this revision. Find (⌘F) also searches body text.

In **Inspect and edit blocks**, press `s` to open the list. Use the arrow keys or Tab and Shift+Tab, then Enter or Space to go to that block. Esc returns to the current selection. The session accepts the `sections` action with optional `offset` and `limit`, or `at`, inside the revision request. Use `studio section-schema` or the session action `section_schema` for the entry schema.

## Save a source-linked transaction

```sh
./librarian studio template "$p" > "$work/edit.json"
open -e "$work/edit.json"
```

Run `./librarian studio schema` without a project or send the session `schema` action. Use the worker’s current `blocks` and `patch` schemas to build the editor. Keep the project’s saved schemas intact. Runtime checks also apply.

Save plain UTF-8 JSON. Preserve `schema` (`librarian.patch.v1`), `source_blake3` and `revision`. Verify that the revision matches the page you edited. Fill `changes` in execution order. This example replaces unmarked text. Substitute the inspected ID and exact current text. For marked text or a marked table cell, include the UTF-8 selection ranges in `edits`, even when retyping the same characters. See the marked text instructions above.

```json
[{"op":"text","id":"BLOCK_ID","before":"CURRENT TEXT","after":"CORRECTED TEXT"}]
```

| Operation | Editor rule |
| --- | --- |
| `text`, `cell` | Supply exact `before` and replacement `after`. Address a merged cell by its top-left `row` and `col`. Include `edits` for marked text. |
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

**Text marks.** For paired blocks or cells with identical text, `studio compare` reports `text_marks` when a strikeout, underline or highlight differs in the saved readings. Each side includes the same half-open UTF-8 byte range and `marks` booleans for `strikeout`, `underline` and `highlight`. Overlapping spans are combined. These differences address the projected reading and make no claim about original word slots or author intent. Inspect the source before relying on a cancellation. Changed wording and unmatched grids require separate review. In the terminal open **Text marks** to see both sides.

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

On macOS the restricted executable also accepts `--watch-host` before `rip`, `studio recover`, `studio reread`, `studio check-held`, `studio check-numbers`, `studio clean` or `studio export`. The host gives the process the read end of a dedicated stdin pipe and keeps the only writer open without sending data. Close the writer to request cancellation. Do not inherit it in other children. An input byte, EOF or pipe failure stops work at a checkpoint. A running native call may finish first. Once publication has started, check the destination and receipt even if no reply arrived. A completed reread is a separate project and survives a stopped comparison. Once the host pipe closes, Studio suppresses error text on stderr. Add `--job-errors` to receive a failure code on stdout. Ordinary shell jobs and `studio session` keep their original stdin behavior.

During desk import, reread or clean, press Esc to request a stop. With caching enabled, once a live likelihood comparison finishes, Ctrl+C in the CLI or Esc in Desk gives the local scorer up to five seconds to close and validate progress. A timeout leaves the last checkpoint unconfirmed. Desk checks the stop request again before publishing and shows the destination if the edition was already saved. Wait for the current operation to return. Completed projects remain available. Esc after completion keeps the result. During desk export, Esc does not request a stop. Wait for publication to finish. In the CLI, Ctrl+C requests a stop during `rip`, `studio reread`, `studio check-held` and `studio clean`. The desk waits for the Studio worker, then reports finished and remaining imports. A stop during publication may still leave a completed project. Unix also handles termination and hangup signals for these jobs. Reread checks at progress boundaries. Inspect the destination after interruption, including any completed batch projects.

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

### Check the optical reading

On a full scan with the accurate Apple Vision reader, Studio can make up to two additional local reads when at least three lines of visible ink fall outside all recognized words. It reuses the rendered sheet. The recovered words carry their own coordinates and `reread: true`. A rejected region contributes no text. This check can miss isolated labels, partly covered lines, ruled grids, dark backgrounds and small print. Compare names and totals with the PDF.

### Check text decoding before export

A PDF can print correctly while its selectable text contains the Unicode replacement character (`U+FFFD`). `rip` and `studio inspect` report `replacement_character_pages` for the active transcript, including running matter. Export checks the chosen edition. The warning follows the current text and table cells. Removing a block or correcting a reading can clear it. Text behind a hidden block stays out of the list.

Add `--fail-on-replacement` to `studio export` or `studio transcript` to stop before writing the destination when an included block or cell contains `U+FFFD`. This check also catches intentionally printed replacement characters. A wrong letter with an ordinary Unicode value can still pass. The list is independent of `pages_needing_ocr`.

Compare flagged pages against the PDF. To try optical reading on page 2, run `librarian studio reread PROJECT --scan-pages 2 --plan-only`. Then replace `--plan-only` with `-o NEW_PROJECT` to work in a separate copy. Check names, amounts and column order again. The selected page loses its previous text layer, links and outline entries in that copy.

The Blocks list labels a passage with a detected strike, highlight or underline. Use Read block to inspect the marked words in a terminal that supports these styles. In a table, Read block shows marks beside the cell address. It also marks the compact grid when every cell matches the saved text. In Edit text and Correct cell, the title identifies the original mark. On a terminal that supports the style, the original letters keep their marks as you type. Inserted letters have no printed mark. Compare with the page image before accepting an edit.

On import, Studio checks whole words against drawn lines, color fills and visible markup. It skips this check on very dense pages above two million potential comparisons. An absent mark does not rule out a revision. Studio preserves the words under visible lines and highlights. In prose, headings and list items, a detected strike uses `<s>`, an underline uses `<u>` and a highlight uses `<mark>`. They describe appearance. A strike cannot tell you whether someone accepted a deletion. Inspect the source before relying on a revision. Table cells use the same three tags in the transcript and the reading copy. Picture descriptions and fenced code have separate renderers.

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

## Compare a printed one with a lowercase L

In terminal Review, **v** inspects the page and **b** saves a private comparison for an eligible, unmarked question. Use an unused `.html` path outside the project. The comparison contains original page pixels, including nearby words, and should stay in the same protected workspace as the original. It is a read-only snapshot. Reopen the question after a change.

~~~sh
librarian --json studio plan PROJECT
librarian --json studio compare-print PROJECT --question N --plan-id ID --mark-revision MARKS --output PATH.html
~~~

Substitute the one-based question number and both IDs from the same plan. Use the same optional `--edition` on each command. Check the document, revision, page and question on the snapshot. Marks in the margins show the approximate position of each word without covering the print. The two groups use the PDF's hidden text to locate other words of similar height on that page. These are search hints, including words outside the areas reread by OCR. The labels may be wrong and weights may differ. The disputed word and examples share a scale. A separate overview shows nearby print. Check the source PDF when the shapes are unclear.

This command requires one original embedded word, its overlapping local OCR alternative, a single digit-one versus lowercase-L disagreement in a numeric token and examples for both shapes. It skips disputed bands and restricts examples to live unedited blocks. It declines uncertain page coverage, annotations, unsupported orientation, unpaired words and stale questions. It never starts a model, exports the OCR text, ranks answers, edits the project or marks a decision. The JSON receipt includes the source and revision, zero-based word slots and the boxes used to produce the crops.

## Inspect a chart

Use this experimental command for a figure drawn with PDF paths and printed labels. A scan may have no usable drawing. Use a fresh, unedited project with its original PDF. The command reads the selected physical page locally and writes JSON to standard output. The report includes source text. Store it with the same care as the PDF.

Build from the workspace root with the normal native prerequisites available. Use the matching native runtime and PDFium configuration from your kit.

```sh
cargo build --locked --release -p librarian-cli --features chart-evidence --bin librarian
reader=./target/release/librarian
project=./report.librarian
"$reader" studio charts-schema
"$reader" studio inspect "$project"
```

Copy `version.revision` from the inspection into `revision`. Set `page` to the physical page number, starting at 1.

```sh
revision='replace-with-the-revision'
page=1
"$reader" studio charts "$project" --page "$page" --revision "$revision"
```

### Review charts from a saved parse

A source build with `chart-evidence` can inspect the same words as the layout file. This works without an editable project. Keep the receipt, the layout and the chart report private. The layout can include words omitted from the reading.

```sh
reader=./target/release/librarian
"$reader" parse report.pdf --words --json --create-output -o review > parse.jsonl
"$reader" charts --schema
```

Read `layout` and `layout_blake3` from the successful parse result. Save that digest separately. A digest obtained from a replacement layout cannot tell you whether you still have the original. Use the saved values and the original regular PDF file. Each file can be at most 128 MiB.

```sh
layout=review/report.layout.json
pin='replace-with-saved-layout_blake3'
"$reader" charts "$layout" --expect-layout "$pin" --source report.pdf --page 3 --page 1
```

Use physical page numbers starting at 1. The JSON schema name is `librarian.layout_charts.v1`. Entries follow the request order. A word slot belongs to this layout’s page, even if a Studio project was made from the same PDF.

| Outcome | What to keep |
| --- | --- |
| Exit 0, `complete` true | Every page was inspected. A page can still have zero observations or unresolved values. |
| Exit 2 with a report | At least one selected page was unavailable. Keep the other readings and the reason for each stop. A stopped page contains no values. |
| Error without a report | Check the source, saved digest, runtime and selection. Request each page once. A report over 4 MiB needs fewer pages. |

Add `--experimental-series` to examine proposals, including estimates. To see the separate Markdown worksheet, add both `--experimental-series` and `--review-markdown` and omit `--json`. A printed label can still be associated with the wrong series. Check each proposed reading against the PDF. The raw Markdown and its layout stay unchanged.

For both a saved project and a parse layout, the reader checks the original PDF again before interpreting a drawing. A number printed vertically inside a bar may have no place in the reading order. The reader can use it for chart inspection only if it can verify the visible characters. Overlapping print, a nearby annotation or a clipped sign can stop inspection. A rotated chapter name that already belongs to a footer does not need this extra check.

If a requested page fails, inspect the original figure before using any of its values. A failed `studio charts` request gives no report. If the same stop prevents a one-shot transcript, omit `--chart-page` to request just the note. The normal publication checks still apply.

### Find the print

In `librarian.chart_review.v1`, check `source_blake3`, `revision` and `page` against the capture first. Each entry in `observations` describes a proposed figure. Use `bbox` in page points from the upper left. For each printed word, `slot` indexes the original page's words from zero. Follow that slot and its bounds to compare the lettering. Some labels sit outside the plot.

The command can refuse an edited project, mismatched source, stale revision or page with a publication hold. The reader also limits the amount of text and drawing work it will attempt. `rejected` counts rejected proposals. `vector_shapes` counts the supported drawing shapes collected from the page. `image_regions` counts the image regions in its original inventory. A page with zero supported vector shapes can still have a picture with printed labels. A chart may still be visible in a scan or use drawing operations this reader does not support. Inspect the source before deciding there is no chart.

| Count | What to check |
| --- | --- |
| `cited` | The displayed number matches the cited text after whitespace removal. A printed value needs its own word slots. A slot used by a tick, label, note or competing value cannot supply that citation. Check which mark the label belongs to. |
| `measured` | A position on the drawing supplied the proposed value. Check the scale, unit and baseline. |
| `unresolved` | A proposed entry lacks a usable number. Keep the gap. |
| `marker_shapes` | Painted symbols can overlap or appear in a key. The number of observations is unknown. |

### Compare percentages beside pictured bars

A slide can paint several bars in a single picture and keep the category names and percentages as PDF text. When `rendered_rows` appears, compare each horizontal bar with the category to its left and the percentage at its right. Follow the word slots to confirm the actual print. Pay particular attention to adjacent rows with the same percentage. A shared label, a stacked fill or a truncated scale can make an apparent match misleading.

`render_pixels` records the two page sizes used for inspection. `frames` gives the registered bar bounds in page points, from top to bottom. These are locations on the visible page. The original image count stays in `image_regions`. The reader needs four or more evenly spaced colored rows with native category labels and positive whole percentages. It can complete a fragment only if the prior picture placements and printed associations agree. This check supplies no calibrated scale, missing values or OCR.

A number can also be a category. For example, a compensation chart might list a dollar amount beside ranges denominated in dollars. If a row has a label and no readable amount, keep the label and leave the value unresolved.

### Inspect a proposed reading

Request a second view to examine associations, estimates and supporting geometry.

```sh
"$reader" studio charts "$project" --page "$page" --revision "$revision" --experimental-series
```

For side-by-side review, add `--review-markdown` to the command above. The worksheet goes to standard output. Each table separates cited values from estimates and unresolved positions. Look up a slot in the JSON for the same source, revision and page. An inferred category or name has no source slots. A repeated bar key points back to its first citation in the same series when both ink and text match. The worksheet names logarithmic axes and any clockwise reading rotation. Locations remain on the original displayed page. Units mentioned in a title or tick stay with that evidence. An endpoint interval concerns a painted bar in axis units. The comparison uses the number in JSON before display rounding. A measured value does not inherit a footnote marker from a tick. It cannot establish a series name. The worksheet omits the full paint inventory. Keep it outside the original project and separate from a transcript. Output over 4 MiB is refused before printing. This option requires `--experimental-series` and cannot be combined with `--json`.

When available, `experimental.unverified_series` holds the interpretation. Compare the category, legend, axis, unit and sign with the page. A missing proposal or a `null` entry leaves the value unknown. Neither view changes the project, the searchable text or the Markdown.

Check `series_status` first. `proposed` means that the proposal contains at least one numeric value. `marks_only` identifies painted candidates with no readings. `no_values` leaves the numbers unresolved. Each available value has a `source` of `printed` or `measured`. Never substitute zero for a missing value.

When `experimental.unit_evidence` is present, each `unit` is a literal substring of the print at its `words`. Look up each slot in the observation. The `at.source` tag distinguishes a `value` (zero-based series and category), a `tick` or `axis_title` (axis index), a `series_name` or `series_group` (series index) and the panel `title`. A title can mention more than one quantity. A tick describes its scale. Neither supplies a missing symbol on a printed value. For an axis with multiword ticks, `tick_lengths` gives the number of word slots per tick in order. The list covers common units and scale marks and can miss others. Never infer a unit from its absence or apply a multiplier automatically.

- A printed value links to its original word slots. A printed total needs a continuous stack on one axis. A name with no word references is inferred. Adjacent panels may share a key. Close line endings can also share an apparent key. In a cluster of lines the reader compares the position and color of the printed names when possible and can leave a label unassigned.
- In a paired bar chart, two headings can name the same measure in different years. The first bar may use one common color while the second uses a separate color for each category. Compare each `bar.ink` and its optional `bar.legend` against the key, even when a series has no common ink. The same color can mean something else in a neighboring figure.
- Two axes may have the same zero and different scales. When both axes can supply a baseline, each bar needs a printed value that fits only the chosen scale, with labels at distinct heights in every series. Even then, the label may be a derived statistic. The worksheet leaves the axis unassigned for those bars. Conflicting printed notation on the same axis, or within a series without an axis, can leave a region with its original words and no proposed readings. A panel heading applies only to the series in that panel.
- A stacked chart can use a different fill for each category and use outlines to identify the layers. Treat these assignments as proposals. The printed total does not verify an estimated component.
- A chart can show dollars or counts even if a slice covers exactly that percentage of a circle. A partially labeled pie needs a printed percentage to estimate the other shares. A conflicting unit prevents this interpretation on pies and normalized stacks.
- The optional `axis_index` indexes this chart's `axes` from zero. Multiple panels can use the same side. `reading_rotation` gives the clockwise degrees from the displayed page to the orientation used for axis names. All rectangles stay in display coordinates. A turned scale leaves the interval check unavailable. Series order alone cannot identify the axis. A fitted curve, proportion or pie may have none.
- A displaced percentage may follow a narrow pointer to a vertex. Check the destination. Nearby lines can cross. A tick by itself supplies no evidence of a data point.
- In `markers`, `outside_ticks` flags a mark beyond the labeled range and `possible_key` flags one that may illustrate a legend. The shape number is local to the captured drawing. A panel of markers can have no numeric series.
- An optional `bar` records a proposed rectangle, RGB paint and whether it is hollow. Individual colors can have their own printed keys. Inspect the bar itself when the series has no common color.

### Check a bar interval

The optional `experimental.bar_check` asks whether a simple bar is consistent with one linear scale. It requires an explicit zero, at least three evenly spaced nonnegative ticks and visible guides at two render sizes. Plain decimals and percentages are eligible. Percentage scales use percentage points. Category and series positions start at zero.

The reader checks the drawn edges, competing paint and clipping. For each numeric tick it also compares the page with a rendering that omits the matching text object. Each upright character needs its own visible contrast edge. A failed ink check withholds all candidate intervals for that page with `tick_ink`. This check cannot verify the character mapping or rule out a partial cover. Inspect the original scale. Apply any external multiplier only after checking the print. The interval calculation omits it.

A short tick can meet the end of a grid line slightly off center. For matching strokes with overlapping ink the full grid line alone supplies the position. The interval allows each guide and bar edge to move by half a point. Positions round outward to 1/1024 point and results to a thousandth of a chart unit. The endpoint label plays no part in calibration. An elevated baseline can make an endpoint different from a segment size.

- `endpoints_only` describes the rectangles. It leaves the legend, units and proposed numbers open.
- `proposed_point_in_interval` compares an unrounded proposal with the interval. A rounded label can still be consistent when its central value is outside.
- `no_cited_value` means the proposal cites no printed number. Look for a nearby label in the PDF.
- A conflict means the interval misses the range for rounding once to the nearest displayed place. Overlap alone cannot confirm the value. Ambiguous notation, an incompatible unit, a second scale or unaccounted paint can leave a comparison unavailable.

Even exact geometry can be paired with the wrong name. Keep these estimates separate from printed facts.

## Keep a receipt for later comparison

A successful `studio export` or `studio clean` returns `receipt_blake3` in its JSON result. The writer calculates the digest of the exact bytes of `receipt.json` before publishing the folder. Save the 64 lowercase hexadecimal characters separately. Later, run `studio verify EDITION --project PROJECT --expected-receipt HEX` with that value. After a combined reread and clean, use the new project that produced the edition.

On Mac, **Verify** in a successful export or cleanup result supplies the writer’s digest and checks the publication project. **File → Verify edition…** still accepts a separately saved digest. Without one, a folder and its included receipt can agree even after both have changed. A matching digest alone establishes neither authorship nor transcription accuracy.

## Chart evidence with a one-use transcript

Build the terminal with the `chart-evidence` feature. Select one or more original pages by number. Each selected page is inspected on the private capture used for the note.

```sh
librarian studio transcript report.pdf -o report.md --chart-page 3 --chart-page 8
```

The Markdown stays the same. On success, standard output carries one JSON receipt with the original PDF digest, a `markdown_blake3` digest of the exact note bytes and `chart_reports` in request order. Each report follows `studio charts-schema`. Match the source digest and physical page before using a source slot. A slot belongs to the page of this capture. Reimporting a PDF with different OCR settings can change the slots. No project is kept.

By default each report includes source words and proposed locations. An empty observations list does not rule out a chart. Add `--experimental-series` only for a separate review of associations, estimates and unresolved positions. A measured endpoint cannot confirm its label or unit. Keep the reports separate from the note and check the drawing before using a number.

The usual transcript checks still apply. Pages start at one and must be distinct. An unavailable inspection or more than 4 MiB of combined compact reports stops the request before writing the note. Select fewer pages or inspect a saved capture. The note is published before the receipt goes to standard output, so check for the note if the output stream closes early.
