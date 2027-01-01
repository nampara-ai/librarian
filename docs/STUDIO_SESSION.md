# Studio session protocol

Start one local child process per open project. Pass the optional edition directory at launch if the editor will display saved cleanup decisions.

```text
librarian studio session draft.librarian
librarian studio session draft.librarian --edition reviewed-edition
```

Use separate pipes for stdin, stdout and stderr. The CLI opens the project before reading requests. Startup failure can end the process without a JSON reply. There is no greeting. Send the first line to initialize the editor. Send the second to reload from disk.

```jsonl
{"id":1,"request":{"op":"snapshot"}}
{"id":2,"request":{"op":"refresh"}}
```

## Framing and state

Send one UTF-8 JSON object followed by LF. Escape line breaks inside strings. The worker processes lines serially and flushes one LF-terminated reply per line. Close stdin at a line boundary to end the session. Drain stdout through EOF. Keep one request outstanding so a framing error with a null ID can be attributed safely.

- `id` is a JSON integer from 1 through 9007199254740991. Use a fresh ID for correlation. The worker has no replay cache.
- The request limit is 16 MiB and the reply limit is 48 MiB, including the envelope and excluding LF. Count encoded bytes. An oversized input is discarded through the next LF or EOF.
- Use the exact fields in the envelope, request, action and change objects. Unknown fields at these levels fail decoding. Operation names use snake case. Omit optional fields to take defaults.
- Success has `id`, `ok:true` and `result`. Failure has `id`, `ok:false` and `error` with `code`, `message` and `outcome`. Branch on the code and outcome. A complete failure reply can report a committed write.

`snapshot` returns the open projection. `refresh` reopens the project and requires the same base map digest. On macOS and Linux, a resident session and the terminal editor also retain handles to the original directory and map. If a replacement copy appears at the same path, even one with the same revision, reopen the intended copy explicitly. Preserve any draft first.

The writer checks the journal contents after staging the new record. It rechecks dependent bookmarks and inspections before publishing. On macOS and Linux, record and image installation use the held directory and check the installed file afterwards. Keep projects in a private local directory. Advisory locking coordinates cooperating editors. It cannot prevent another process from writing between the final check and the rename. If confirmation fails after a rename, inspect the original folder and any moved copy before retrying. Other platforms use path and metadata checks with weaker identity guarantees.

A local host may send `{"op":"snapshot","include_binding":true}` to obtain an additional `binding` for the open directory and map on macOS and Linux. Other systems return null. Studio compares it before transferring an unsaved draft or switching workers, and supplies it to jobs that stage images, read or export the open project. A binding only checks continuity while the project is open. Keep the revision pin. Use a fresh picker selection to switch copies.

Both return the following summary fields. `studio inspect PROJECT` returns the same summary when `--page` is omitted.

`uncertain_reference_pages` lists one-based PDF pages where an edited table reference needs comparison with the print. This uses the transcript, including running material. After a write, fetch a new snapshot and match its source digest and revision before replacing the list. A write acknowledgement alone says nothing about these warnings.

`history` contains `undo` and `redo`. Each is null or a single `{op,count,page,row,col}` target for the next transaction in that direction. `count` covers all changes. `op` and the location describe only the first change. `page` is one-based or null if unavailable. `row` and `col` are zero-based for a first `cell` change and null otherwise. No block ID or edit text is included. For a large transaction, save the target before undo or redo and use its page to navigate after success. Request a new `snapshot` for the next targets. Write replies omit `history`.

| Field | Meaning |
| --- | --- |
| `version` | `{source_blake3,revision,legacy_history,sequence,can_undo,can_redo}`. `sequence` counts journal events. Use the two flags for history controls. |
| `source` | `{name,bytes,blake3}` for the source PDF. |
| `sensitive_pages` | One-based page numbers requiring an explicit decision before command-line export or cleaning. |
| `pages` | Coverage records with `page,kind,native,embedded,local,excluded,images,unexamined_regions,index,contents` and optional `overlays` counts. |
| `pending_ocr_pages` | One-based pages with at least one unread raster region that still passes `needs_reading`. An adequate text layer can leave an unread region out of this count. Use this list even when empty. The separate `unexamined_regions` count includes scans with adequate text. |
| `reading_hold` | A message naming the first affected page, or null. A live block outside Evidence and Background refers to a missing word or one excluded as invisible in its text, marker or table cells. |
| `stats` | Project extraction statistics. |
| `blocks`, `visible`, `findings` | Counts. Visible blocks are live members of `content`, `index`, `contents` or `divider`. |
| `damaged_images` | IDs of live blocks whose attached image bytes could not be verified or read. |

Every other request uses `op:"at"` with the opaque string `revision` and one nested `action`. Replace `R` below with `result.version.revision` from the current summary or write. Keep the revision that produced each displayed selection. A source digest identifies the PDF across edits. Only the revision pins the projection. The worker checks it against memory before dispatch and rechecks writes at the disk transaction boundary. External edits can leave reads on an older snapshot. Refresh after another writer runs.

On opening an older project, Studio replays the journal against the original word slots, then screens hidden native words in memory. It does not rewrite the source map or journal. The check follows recorded word references. It cannot recover missing evidence or identify unsupported text copied into a block without those references.

## Read actions

```jsonl
{"id":3,"request":{"op":"at","revision":"R","action":{"op":"page","page":1,"words":true}}}
{"id":4,"request":{"op":"at","revision":"R","action":{"op":"preview","page":1,"width":1200}}}
{"id":5,"request":{"op":"at","revision":"R","action":{"op":"findings","page":1}}}
{"id":6,"request":{"op":"at","revision":"R","action":{"op":"markdown","transcript":false}}}
{"id":7,"request":{"op":"at","revision":"R","action":{"op":"search","query":"the","offset":0,"limit":50}}}
```

### Page and evidence

`page` returns `{version,page,route,width,height,pdf_to_view,blocks,source_boxes,words,overlays}`. Its `result.page` is the coverage object from `pages[page-1]`. Read the number from `result.page.page`. In a `preview` reply `result.page` is the number itself. `route` may be null.

An optional `printed_grids` array lists edited native table IDs on this page whose cell text and placement still match the original. The editor can retain the printed pixels and physical cell targets for these tables. Discard this hint when changing revisions. It has no bearing on character ownership, reference checks or publication. Without the hint the editor redraws edited grids.

An optional `table_reference_checks` object maps table IDs to findings for this page and revision. For `scope:"cells"`, `cells` contains zero-based [row, column] pairs at physical top-left addresses. For `scope:"table"`, inspect the whole table. Reading a finding does not clear it.

For tables containing recognized printed symbols, `page` and `studio inspect --page` also return `table_symbols[block.id]`. Each entry has a zero-based `row`, `col` and source `crop` in page view points. Show this region of the source image in the corresponding cell for an illustrated reading copy. The text stays available for inspection. A saved change to the cell replaces the symbol with the edited text. Moving or resizing a table changes where the cells appear. Symbol crops stay in the original PDF coordinates. Read the map again after an edit or undo and treat missing entries as ordinary cells. The field is omitted when empty.

When present, `scan_frame` gives the full page bitmap's `width_px`, `height_px` and `deskew_degrees`. The angle is counterclockwise about the image center with the original bitmap dimensions retained. Use the word's `bbox` with `scan_top` in place of y when supplied. Multiply the horizontal and vertical coordinates by the corresponding pixel dimension divided by the page dimension. These coordinates refer to the deskewed image. To locate the region on the unrotated bitmap, rotate all four corners clockwise by the same angle about the bitmap center. A frame records the sampling space only. Individual measurements can be absent. Keep the ordinary geometry for editing.

Use `source_boxes[block.id]` to locate each block's **original** rectangle on this page, even when the current block has moved or was removed. This object also appears in `studio inspect --page N`. Both forms return it with or without the word array. An insertion has no source entry. The current destination is `block.bbox`. For pictures, the selected source crop is `block.crop`. A rectangle can contain ink from adjacent blocks. Match the original word slots to locate a line within it. Older binaries may omit the map altogether.

Omitting `words` or sending `words:false` returns `words:null`. With `words:true` the result contains the entire original page array, including hidden and excluded words. Only `[]` means the requested list was empty. Neither setting filters blocks or changes slot numbers.

| Address | Interpretation |
| --- | --- |
| `page` in a request, block or hit | One-based physical PDF page. |
| Block `id` | String used for selection and editing. `order` is document-wide reading order and can change. |
| Word slot | Zero-based index in the original page array. Resolve block and cell `words`, `marker`, finding slots and review `words` and `other_words` before filtering. |
| Cell `row,col` | Zero-based top-left address, including merged cells. Omitted `rowspan` and `colspan` default to 1. |
| Text position | Zero-based UTF-8 byte offset in the exact current field. Span and hit ranges are half-open `[start,end)`. |

Each word has `text,bbox,font,size,line,baseline,hyphen,origin,confidence`. Optional flags include `hidden,rotated,corroborated`. `quarter_turns` gives clockwise rotation when present. Coverage `excluded` is a count. Word `excluded` is absent for an included word. Otherwise it is `"invisible"`, `"no_contrast"`, `"unanchored_ocr"`, `"covered"` or an object such as `{"ocr_conflict":0}`. The number points to the competing slot on the same page. Keep both records.

Blocks include removed blocks and all layers. Fields are flat. `role` describes the element and `layer` controls reading visibility. `evidence` gives the basis for the role (`layout`, `ruling` or `declared`). `origin` on blocks and words is `native`, `ocr_layer`, `ocr` or `model`.

| Block data | Fields |
| --- | --- |
| Common | `id,page,role,layer,text,bbox,order,font_size,bold,origin,evidence,confidence` and optional `words,spans`. Missing lists are empty. Missing `edited,removed,continues,tight` mean false. |
| Text | Headings can have `level`. List items can have `indent` and a `marker` slot. Spans have `start,end` and optional `bold,italic,code,link`. |
| `table` | `rows,cols,cells`. Cells carry `row,col,text,bbox` and optional spans of rows or columns, `header` and `words`. |
| `picture` | `text` holds alternative text. `caption_id` links a caption. `crop` selects PDF source geometry and `image_asset` identifies an attached image. |

The text roles accepted by `structure` are listed under Editing and history. A returned block can also have role `hidden`.

For string indexing use Rust byte boundaries, Swift `String.UTF8View` or JavaScript `TextEncoder`. Convert UI selections back to bytes in the unmodified field. In `AéB` the range for `é` is `[1,3)`. Preserve whitespace and Unicode normalization in `before` values.

`findings` returns `{version,findings}` for all pages or the supplied `page`. Each entry has `page,reason,count` and may include `block,words`. These are extraction findings. An omitted `words` array means the finding lists no slots. The session returns the stored findings even when the page survey is missing.

### Schema and Markdown

```jsonl
{"id":15,"request":{"op":"at","revision":"R","action":{"op":"schema"}}}
{"id":16,"request":{"op":"at","revision":"R","action":{"op":"markdown","page":1,"transcript":true}}}
```

`schema` requires the current revision. Its result contains exactly `blocks` and `patch`, the running worker's JSON Schemas for `SourceMap` and `Patch`. Keep the request revision with the result. Project schemas saved at creation can predate newer edit operations.

`markdown` reads the current revision and writes no files. Omit `page` for the whole document and a result of `{version,markdown}`. Attached images can appear as relative `assets/<digest>.png` references. Supply a positive integer `page` within the project for a text-only preview. The result is `{version,page,markdown}` with the requested page number.

Set `include_ranges:true` with a single `page` to add `ranges`. Each `{start,end,blocks}` links a half-open UTF-8 byte range in the returned Markdown to block IDs in rendering order. Page markers, separators and bodies with ambiguous page-local IDs remain unlinked.

Reading (the default) omits page markers and running matter. Set `transcript` to true to include running matter and `<!-- page N -->` markers. A single-page Transcript includes only the requested page's marker.

For cropped figures linked to captions and for cover art, text-only Reading lists eligible visible native words under **Figure labels**. It reports the number of hidden or optically inferred label words omitted. Transcript includes those words under **Unverified figure text**. `alt` and `place` preserve automatic crop handling and source labels. An explicit `crop` requires each label word to fit entirely inside the rectangle, even if the coordinates match the automatic crop. Illustrated Reading skips automatic trimming for explicit crops.

An explicit `alt` description remains separate even when it repeats the caption. `replace_image` clears a description inherited from a linked caption and keeps an explicit description. The replacement carries no source label words into the output. The caption block stays in place.

In simple table grids, text-only Reading marks non-header cells identified as possible symbols with `No reliable reading` for an empty cell or `Symbol not transcribed` for a nonempty one. Transcript uses the cell text without those substitutions. In eligible OCR grids, a `cell` edit overrides the printed symbol at that address even when `after` equals `before` or is empty. Reading uses the supplied text and illustrated Reading omits that cell's symbol image. Other cells retain their own eligibility. Undo the edit to remove the override. Studio reconstructs overrides and automatic crop handling from history during replay.

### PDF overlays and covered words

A summary includes `sensitive_pages`. These pages have a redaction annotation, a word marked covered or an incomplete or absent annotation survey. Warn before sending content to a model or writing an edition. The separate `studio clean` and `studio export` commands require `--sensitive-copy` when the list is nonempty. This permits a sensitive internal working copy. Local session replies, raw Markdown and project files can reveal marked text regardless of this option. An empty list cannot establish that redactions are effective.

Coverage `overlays` holds `{fields,signatures,annotations,redactions,complete}`. `fields` includes signature widgets and `annotations` includes redaction annotations. Counts include hidden items. In a `page` reply these counts are under `result.page.overlays`. The separate `result.overlays` holds `{complete,items}` even when `words` is false.

Without a survey, as in older projects, coverage omits `overlays` and `result.overlays` is null. Coverage is unknown. With `complete:false` the recorded items remain available but others or their locations may be missing. Treat `items:[]` as a negative survey result only when `complete` is true. Use the summary for the combined list of pages subject to the publication check.

Each item has `{index,kind,bbox,hidden}`. `index` is the zero-based PDF annotation position. Skipped links can leave gaps. `bbox` is a display rectangle or null. `hidden` records a PDF request to omit the item from display. Field kinds are `checkbox`, `radio`, `text_field`, `choice`, `signature` and `widget`. Other kinds are `note`, `markup`, `redaction`, `attachment` and `other`.

| Finding `reason` | Meaning |
| --- | --- |
| `form_fields`, `signature_fields` | Counts of non-signature and signature widgets respectively. |
| `annotations`, `redaction_annotations` | Counts of other annotations and redaction annotations respectively. |
| `overlay_survey_incomplete` | A recorded survey is incomplete. A missing survey alone produces no finding. |
| `redaction_overlap` | Original word slots whose boxes intersect a recorded redaction rectangle, including excluded words. Each slot counts once. Items without rectangles cannot be checked. |
| `redaction_check_incomplete` | The page comparison limit stopped the overlap check. Reported hits can be partial. |
| `covered_text` | Original word slots marked `covered`. The check looks for a word fully inside a fill rectangle with nearly uniform rendered pixels. Hidden words also require a dark surface. Partial or patterned covers can escape detection. |

Overlap alone does not exclude a word. A signature field does not establish that anyone signed the PDF or that a signature is valid. Neither the survey nor the pixel check establishes that sensitive text was removed. `words:true` can expose the original text.

The separate `studio forms` command reads the original PDF. It does not add form values to session responses. Use `--revision` to pin the open revision and `--page` to select a single PDF page before requesting private value evidence. See [form inspection](PDF_STUDIO.md#inspect-original-form-fields).

Overlay items carry no field values, note bodies, signature payloads or attachment contents. Studio can represent non-hidden fields with usable boxes in one `picture` block with nearby context. A larger picture can already cover the fields. An incomplete survey calls for a full-page picture. These pictures assign no words to widgets. Previews and exported images can disclose field values and surrounding text.

### Preview geometry

Page `width,height` and all page rectangles use display points with the origin at the top left, x increasing right and y increasing down. A rectangle is `{x,y,w,h}` with width and height. Geometry uses `f32`. When present, `pdf_to_view` is `[a,b,c,d,e,f]`. It maps original PDF user coordinates `(x,y)` to `(a*x+c*y+e,b*x+d*y+f)`. Apply it only to raw PDF coordinates. Page boxes and PDF previews already share display orientation. A null transform supplies no mapping from raw PDF space.

`preview` requires `page` and integer `width` from 100 through 4096 pixels. Optional `block` is a live block ID on that page. The result is `{version,page,info,png}` with a numeric page and standard Base64 PNG bytes. The PNG must fit 32 MiB before Base64 encoding. Reduce width if the PNG exceeds this limit. Attached PNGs also have decode limits of 12,000 pixels per axis and a 128 MiB allocation budget before resizing.

On Unix the session can retain one rendered PDF frame in memory within a 16 MiB cache budget for block previews on nonsensitive pages. Reuse requires a verified source, stable file identity and a matching frame key including page and width. Full-page requests, attached images and sensitive pages discard the frame. The session also clears it on `refresh`, `edit`, `accept`, `undo`, `redo` and errors during action handling.

| `info` fields | Units and meaning |
| --- | --- |
| `page_width_pt,page_height_pt` | Display page dimensions in points. |
| `frame_width_px,frame_height_px` | Actual full render size before cropping. The target width applies to this frame. Height is capped at 5500 pixels. |
| `x_px,y_px` | Top-left pixel edge of the returned image in the frame. Both are zero for a full frame. |
| `width_px,height_px` | Actual PNG dimensions. |
| `whole_page_fallback` | True when a requested text or table block has no usable source region and the full page was returned. |
| `source_rect` | Display-point rectangle of the returned pixel edges for a PDF render. Null for an attached image. |

Without `block` the renderer reads the original PDF page. A PDF-backed picture uses `crop` when present, otherwise `bbox`. Text and table evidence follows the original words through edits and moves. Show a page-level preview when `whole_page_fallback` is true. The renderer clips to the page, floors the left and top edges and ceils the right and bottom edges. Use the returned frame size and origin for overlays. For a local PNG pixel edge `(u,v)` the page point `(X,Y)` and inverse are

```text
X = (x_px + u) * page_width_pt  / frame_width_px
Y = (y_px + v) * page_height_pt / frame_height_px
u = X * frame_width_px  / page_width_pt  - x_px
v = Y * frame_height_px / page_height_pt - y_px
```

Undo UI scaling and letterboxing first. Scale the two axes independently. Transform both rectangle corners and clip overlays to the PNG. An attached image returns the whole asset, reduced to fit the requested width and height cap if needed. Its frame has no PDF mapping. Use the block's destination `bbox` for placement. Keep source word and cell boxes anchored when moving a block.

### Inspect one cell

Send this request at the current project revision. Supply the table block ID from the same page and use the upper-left, zero-based row and column of the saved cell.

```json
{"id":36,"request":{"op":"at","revision":"R","action":{"op":"trace_cell","page":1,"block":"BLOCK_ID","row":1,"col":2}}}
```

A response contains `version` and `trace`. Confirm the source digest, revision, page, block and target address before showing the result. A session reopens the project to check the binding and revision for this request. Use `refresh` to take up changes made elsewhere. A moved or replaced project may require a fresh session.

- `target` and every member of `links` include `row`, `col`, saved `text`, a source `bbox`, `kind`, `edited` and `inferred`. A link can represent a row label, a section, a column heading or a piece of an amount. A linked heading outside its printed span has `inferred` set. Even an in-span heading depends on the table reconstruction.
- `row_role`, `header_source`, `origin` and `review` give context for the reading. Review codes concern the table. A link can be wrong even if the list of codes is empty.
- `amount` can be null. Its decimal string represents the displayed units. A separately printed sign or currency can point to the heading above the digits. The request stays within one table. It does not carry over units from a previous page or perform a separate band check.
- Source boxes remain in original page coordinates after moves or edits. Discard the result when the saved revision or selection changes. Keep unsaved drafts separate. Treat the reply as private document content.

Removed tables, hidden layers, missing anchors and excessive requests fail without a partial reply. The response is limited to 128 links and 128 KiB of combined cell text.

### Section navigation

**Find headings.** `studio sections PROJECT --query "menu commands"` filters the current heading titles before pagination. Matching lowercases the text and collapses whitespace. The phrase must contain a nonspace character. The session `sections` action accepts the same optional `query`. Do not combine it with `at`. The one-based `ordinal` of a heading refers to the unfiltered list for this revision. It stays the same in a filtered list and in an enclosing path. A new revision can change it. Use the block ID and revision to jump.

Send `{"op":"sections","offset":0,"limit":50}` inside a revision request for a page of visible headings in current reading order. The default offset is zero. Limits run from 1 to 200 and default to 50. Send `{"op":"sections","at":"BLOCK_ID"}` without pagination for the path enclosing a visible block. This includes the target if it is a heading. A visible block before the first heading can have an empty path. Unknown, removed and hidden blocks fail.

The result includes `version`, `at` (null for a list), `total`, `offset` and `items`. A path starts with the outermost heading and includes up to six levels. Each item has `block_id`, `parent_id` (null at the root), `title`, `level`, `layer`, `edited`, `evidence`, `page`, `last_page` and `last_block_id`. Endpoints are inclusive. Several headings can share a PDF page. The path resets at transitions between contents, body and index. Divider blocks belong to the index.

Use `{"op":"section_schema"}` for the JSON Schema of an item. The existing `schema` action still returns exactly the block and patch schemas. Discard cached sections on a revision change, including after undo or redo. Use `refresh` to pick up external saves. Treat titles as private document data.

### Search and pagination

`search` takes `query` and optional `page,include_hidden,include_removed,offset,limit`. The query must fit 1024 UTF-8 bytes before trimming and contain non-whitespace. Literal matching lowercases Unicode scalars, maps final sigma to sigma and collapses whitespace runs. Matches stay within a field. The default scope is visible blocks excluding role `hidden`. `include_hidden:true` includes all other live blocks. `include_removed:true` independently includes removed blocks.

The result is `{version,results}`. `results` has `source_blake3,total,offset,limit,hits`. Hits are non-overlapping in block order, then cell row and column order. A table with cells searches each cell once. Each hit has `block_id,page,role,layer,removed,row,col,start,end,snippet`. Null `row,col` select block text. Otherwise use the addressed cell's text. The snippet is abbreviated for display and has its own spacing.

`offset` skips matches, starting at 0. `limit` defaults to 50, clamps to 200 and accepts 0 for count only. For a positive limit advance by `hits.length` until reaching `total` or receiving no hits. Keep the query, scope and revision fixed. Restart after a revision change. Only search supports offset pagination. Request findings or Markdown by page. Plans cover the whole project.

On `response_too_large` for a dense page, request the same page and revision with `words:false`. The worker sends no partial list. If the blocks alone exceed 48 MiB, use a full-page `preview` and page-scoped `search` for inspection. Neither returns the missing word array. Disable source highlights that need it. A PNG over 32 MiB before Base64 yields `rejected`, not `response_too_large`. Try a smaller width.

## Review actions

```jsonl
{"id":8,"request":{"op":"at","revision":"R","action":{"op":"plan"}}}
{"id":9,"request":{"op":"at","revision":"R","action":{"op":"plan","attach":true}}}
```

`plan` builds a full review sheet locally. Its result has top-level `revision,source_blake3,plan_id,mark_revision,questions,decisions,origins,marks,settled,unresolved,unaligned,protected_blocks,conflicts`. The last three fields are counts. `settled` records alternatives already present in edited blocks. Each row has `page,block,words,other_words,offset,current,alternative,source`. Here `current` is the original reading and `offset` locates `alternative` in the edited text. `unresolved` holds OCR conflicts outside the selectable list. By default each unresolved row reports only `page` and `reason`. Request `include_alignment:true` for the private row with `page,block,words,other_words,current,alternative,reason`. Its `block` can be null.

`include_alignment` and `attach` default to false and operate independently. `include_alignment:true` adds `alignment` and `inspections` for [Private OCR inspection](#private-ocr-inspection). The default plan still contains `unresolved` and `settled`. Treat every plan as private. Source readings can expose hidden, excluded or masked text.

The session `plan` action accepts no scan path. For a separate scan comparison use `studio plan PROJECT --against SCAN`, optionally with `--edition EDITION`. See [Compare questions with a saved scan](PDF_STUDIO.md#compare-questions-with-a-saved-scan). Join `optical_evidence.questions` to the same plan by one-based question number. For example, key `"1"` refers to `questions[0]`. Keep the scan revision separate from the project revision used for writes.

### Questions and bookmarks

A question contains `page,block,words,other_words,offset,current,alternative,left,right,source,reason,support,review`. `offset` locates `current` in the pinned block text. `review:true` calls for human assessment. Keep `questions[i]`, `decisions[i]` and `marks[i]` together. Send **i + 1** from the full sheet even after sorting or filtering the UI.

For `alternative_ocr`, `words` identifies the active reading and `other_words` the displaced reading. Draw each from its own source word boxes on the full PDF preview. A block preview skips excluded words and may not contain both readings. Never translate these boxes when `place` moves the block's `bbox`. For `document`, `english` and `recovery`, `other_words` is empty. There is no separate alternative rectangle.

Read `origins[i]`, `decisions[i]` and `marks[i]` alongside `questions[i]`. A null origin means the question has no attached assessment. Otherwise `kind` is `manual`, `inspect_source`, `human_mark`, `likelihood`, `votes`, `abstain`, `invalid_answer` or `unknown`. For `inspect_source`, both choices needed visual review before inference. This keeps the question in the held queue without attributing a preference to a model. `mark_then` records the bookmark at cleanup, if any. The boolean `both_require_review` on an attached origin describes the current document-wide comparison rule independently of that bookmark. When true and `marks[i]` is null, include the question in Held even if the recorded origin is `human_mark`. Only `held` records a withheld preference. Older clients may omit `both_require_review`. Optional `held` gives the saved model choice of `keep` or `recommend` when a `votes` or `likelihood` assessment recorded `plausible_readings` as the reason for holding that choice for human review. The decision remains `review`. A `keep` decision alone cannot identify who made it. Preserve unknown provenance on older files. Current bookmarks may suppress a recommendation without changing the saved origin.

`attach` defaults to false. Decisions then stay null. True requires `--edition` at startup. The worker matches `receipt.json` to the source and revision and checks the digests of `text.md`, `changes.patch.json`, `review.json` and, when its digest is present, `edition.md`. It checks the audit schema, identity, page scope, exact ordered questions and decision constraints. A mismatch rejects the request. Questions outside a page audit have null decisions.

`marks` always reports current bookmarks (`keep`, `later` or null), not those recorded at cleanup. Either mark turns an attached `recommend` into null without hiding `keep` or `review`. Decisions are advisory. Neither `mark` nor `accept` requires an attached edition. No model runs during `plan`.

Use `R`, `P` and `M` from the same sheet's `revision`, `plan_id` and `mark_revision`. `plan_id` binds the revision and ordered questions. The independent mark pin tracks bookmark writes. The following requests are alternatives for an unmarked first question.

```jsonl
{"id":10,"request":{"op":"at","revision":"R","action":{"op":"mark","plan_id":"P","mark_revision":"M","questions":[1],"status":"later"}}}
{"id":11,"request":{"op":"at","revision":"R","action":{"op":"accept","plan_id":"P","mark_revision":"M","questions":[1]}}}
```

For `mark` only, the session can retain one plan’s ordered, distinct question keys, source digest, revision, plan ID and bookmark stamp for up to 16,384 questions. Matching pins reuse only the keys. The worker still checks the current project and rereads bookmarks under lock. Larger plans or cache misses rebuild the list. Indistinguishable questions cannot be bookmarked.

`accept` always rebuilds questions and checks current marks. Neither write revalidates attached advice. Fetch a fresh attached plan before displaying decisions after a mark changes. Clearing a mark can reveal a previously suppressed recommendation.

- Both require a nonempty array of distinct, in-range, one-based question numbers. Reload the sheet when a pin changes and ask the user to confirm any changed selection.
- `mark` takes `keep`, `later` or `clear`. It returns `{version,mark_revision}`. Text history stays unchanged. Adopt the returned stamp even for a repeated status. Bookmarks persist by question identity. Storage is limited to 65,536 marks and 8 MiB.
- Clear marked questions before accepting them. `accept` rebuilds the choices, checks the pins and applies the selected alternatives together. It takes no replacement strings or offsets. It returns the history write result below.

### Compare the original print

With `include_alignment:true`, `plan` also lists one-based question numbers in `compare_print`. These are possible digit-one versus lowercase-L comparisons. Request an unmarked question with the same edition and the current identifiers.

~~~json
{"id":42,"request":{"op":"at","revision":"R","action":{"op":"compare_print","plan_id":"P","mark_revision":"M","question":1,"attach":false}}}
~~~

A successful reply includes the version, source, revision, question list and bookmark identifiers, one-based page and question, two original excerpts (`word` and `line`) and the `digits` and `letters` arrays. Each excerpt has a zero-based source word slot, base64 PNG, integer width and height, and a word rectangle in crop pixels (`left`, `top`, `length` across and `rows` down). The larger excerpt provides context. Show the other excerpts at one common scale. Compare the print directly. The example labels come from OCR and can be wrong.

Send the same request with `confirm_only:true` after decoding the images and before showing them or changing magnification. This rechecks the question, current project and marks without drawing the page again. A successful reply gives the same identifiers, `confirmed:true` and the original word `slot` without any pixels. Compare all identifiers and the slot. This is a point-in-time check. Keep the original revision and mark checks for every decision.

Treat these images as private PDF content. Discard them on navigation or any revision, edition or decision change. A candidate can still be refused, including when no matching example exists for one shape, page coverage is uncertain or the page is sensitive. Opening a comparison does not change review marks, the journal or the active revision.

### Private OCR inspection

An inspection records that the operator examined a pair. Both readings remain visible. The operation leaves text, history, bookmarks, decisions and `unaligned` unchanged. These rows have no question numbers and cannot be marked or accepted.

```jsonl
{"id":17,"request":{"op":"at","revision":"R","action":{"op":"plan","include_alignment":true}}}
{"id":18,"request":{"op":"at","revision":"R","action":{"op":"inspection","plan_id":"P","mark_revision":"M","stamp":"S","pair_id":"I","reviewed":true}}}
```

`alignment.unresolved_indices` gives zero-based positions in the full `unresolved` array. `alignment.non_ocr` contains other failed matches with the same evidence fields plus `source`. The two lengths sum to `unaligned`.

Eligible pairs can occur anywhere in `unresolved`, including rows with reason `edited block`. The alignment subset describes failed matches. It does not determine inspection eligibility. An operator can examine a pair after editing the block. The inspection confirms only that they checked the source. The saved wording may differ from either OCR reading.

`inspections` returns `{stamp,entries}`. Each entry has `{unresolved_index,pair_id,reviewed}`. Join it to `unresolved[unresolved_index]` before sorting. Count entries with `reviewed:false` for remaining work. Only listed OCR pairs qualify. The worker checks ownership, unique slots, word boxes, conflict links and both source readings. Other rows remain view-only. If `inspections` contains `{error}`, show the evidence and disable status changes. Progress is unknown.

Use `R`, `P`, `M` and `S` from the same private plan and `I` from the selected entry. Set `reviewed:false` to reopen the pair. For an attached review send `attach:true` on both actions. The worker rebuilds the sheet, revalidates any requested edition and checks eligibility and the current stamps. Success returns `{version,stamp}`. Adopt the new stamp even when the status was already set.

The desktop grants the control only while the selected pair's source page is displayed for the current sheet and revision. Navigation revokes that grant. Locate the pair again after a reload. The worker checks the supplied identities and state independently. A pair ID carries no proof that a person viewed the page.

The standalone commands use the same pins. Use `--status open` to reopen a pair. Pass the same `--edition DIR` to both commands for an attached review.

```text
librarian studio plan draft.librarian --include-alignment
librarian studio inspection draft.librarian --revision R --plan-id P --mark-revision M --stamp S --pair-id I --status reviewed
```

### Inspection storage and progress

The project sidecar `inspections.json` contains `source_blake3`, `previous_blake3` and a sorted, unique `reviewed` array of pair IDs. The stamp is the BLAKE3 digest of the exact file bytes. An absent file starts with an empty set and the digest of zero bytes. Each write records the preceding stamp and rechecks it under the project lock before publication. The file must be a regular file with one link. Status is unavailable on platforms without the Unix link check. The limits are 8 MiB and 65,536 saved IDs. The worker limits the candidate list to 65,536 unresolved OCR rows.

A reread copies a validated `inspections.json` under the parent read lock. Only eligible pairs with matching identities show the saved status. The copy has its own inspection history. A damaged, mismatched or linked file blocks publication. If the platform cannot check link counts, a reread requires this sidecar to be absent.

Reload the private plan after edits, undo or redo. The versioned pair identity binds the source, page dimensions, both slot lists, word records and readings to the owning block's page, ID, slots, text, visibility, layer and removal state. Unrelated edits preserve matching progress. Changing the owner's text changes the identity even if the two source readings stay the same. Saved IDs remain in the sidecar and can match again if undo restores the pair.

Inspection status and private alignment details stay out of exported editions, cleanup audits and model requests. Cleanup `review.json` still records `unresolved`, `settled` and `document_unaligned`. Keep that audit private.

## Editing and history

For a disposable project with a sufficiently large first page and an unused ID, substitute the current revision for `R`. Use each new revision for the next line.

```jsonl
{"id":12,"request":{"op":"at","revision":"R","action":{"op":"edit","changes":[{"op":"insert_text","id":"user-note","page":1,"bbox":{"x":12,"y":12,"w":100,"h":24},"text":"Draft"},{"op":"text","id":"user-note","before":"Draft","after":"Revised"}]}}}
{"id":13,"request":{"op":"at","revision":"R","action":{"op":"undo"}}}
{"id":14,"request":{"op":"at","revision":"R","action":{"op":"redo"}}}
```

`edit` takes 1 through 16,384 ordered changes in one atomic transaction. Send only `changes` alongside the action `op`. The worker constructs the patch. Each change has `op` and string `id`. Existing targets must be live. New IDs must be unused and match `^user-[A-Za-z0-9_-]{1,91}$`. Removed IDs remain reserved. Each `before` and `next_before` must equal the complete field at that step. Replacement, insertion and alternative text must fit 1 MiB each without NUL.

| Change `op` | Additional fields | Effect and constraints |
| --- | --- | --- |
| `text` | `before,after` and `edits` for marked text | Replace block text. Tables and pictures have separate operations. |
| `cell` | `row,col,before,after` and `edits` for marked text | Replace one cell at its top-left address. The worker rebuilds the flattened text and preserves measured marks on untouched cell text. |
| `restore_cell` | `row,col,before` | Restore a previously edited cell and its original source spans. Use the top-left address and the full current text. Reject a missing original, ambiguous grid or stale address. Earlier readers cannot replay this operation. |
| `split` | `before,offset,new_id` | Keep the prefix under `id` and insert the suffix immediately after it. Use a UTF-8 boundary leaving both parts nonblank. |
| `join` | `before,next,next_before` | Absorb the next visible block on the same page by ID. Transfer word slots and mark the second block removed. |
| `place` | `bbox` | Set destination geometry. Source crop and evidence stay fixed. |
| `crop` | `bbox` | Set a picture's PDF source crop, clear its attached asset and move it to `content`. |
| `replace_image` | `asset` | Set a picture's staged asset, clear the crop and move it to `content`. |
| `alt` | `text` | Set picture alternative text. |
| `structure` | `role`, optional `level` | Set a text role and clear outgoing continuation. Only `heading` requires a level from 1 through 6. Omit or send null for other roles. |
| `reorder` | `after` | Move after another live ID on this page. Null or omitted places it first on the page. |
| `remove` | none | Mark the block removed. |
| `insert_text` | `page,bbox,text` | Append a new content paragraph to the page. |
| `insert_image` | `page,bbox,asset,alt` | Append a new content picture from a staged image. |
| `insert_crop` | `page,bbox,alt` | Append a content picture from the original PDF. `bbox` sets both the source crop and initial placement. Use `place` to move it independently. |

Submitted boxes require finite values, nonnegative `x,y`, positive `w,h`, `x+w <= width+0.001` and `y+h <= height+0.001` in page points. Source boxes can straddle the page. `asset` is the staged PNG's BLAKE3 digest in 64 lowercase hexadecimal characters. The worker checks the regular file under `assets`, the 64 MiB limit, the digest and the PNG signature. This checks file contents, not authorship. A preview also has to decode the image.

`text` and `cell` reject `evidence` and `background` layers. `structure` accepts `title`, `heading`, `paragraph`, `list_item`, `code`, `caption`, `footnote`, `header`, `footer` and `page_number` on non-table, non-picture blocks. The last three use `running`, the others `content`. Reclassifying a nonvisible block checks for slots already visible on that page.

**Checking an edited reference.** For a visible content table with a specific flagged address, `reference_preview` takes the same `page`, `block`, `row` and `col` as `trace_cell`. The session returns the current version, the address and an `original` field with the first text and its superscript or subscript ranges. Keep these original words private. Display the current and original readings with their positions even when the plain strings agree. The operation never restores anything itself. Continue to send the complete current `before` and the same revision with the separately confirmed edit.

**Editing marked text.** For `text` and `cell`, include `edits` for every change to a paragraph or cell with a printed underline, strikeout, highlight, bold span, italic span, superscript or subscript. Supply the UTF-8 replacements even if `before` and `after` are identical. Omit the change to leave the field untouched. The terminal and Mac editors record the selections. In the terminal, the visible marks follow the original letters as you edit. Previously committed operations keep their original replay rules.

Send 1 to 16,384 replacements in order. Each has `start` and `end` in `before` (end excluded) and `new_end` in `after` (also excluded). All offsets count UTF-8 bytes at character boundaries. The replacement starts after the unchanged bytes since the previous replacement. The reader checks those bytes and the final suffix. Ranges cannot overlap. A cut and its replacement cannot both be empty. Retyping the same letters removes their original marks, even when the full text stays the same. With explicit ranges, styling follows only the original bytes that survive. For a deletion at the start of a block, `new_end` is zero.

Split and join require unlinked, nonblank `content` paragraphs with valid spans, placement, continuation and distinct usable source slots. List metadata and caption links disqualify a paragraph. A new split with evidence must retain the original non-whitespace letters and align the entire text to whole source words in order. Retyping the same characters can change which source words survive. Previously saved operations still replay. For recorded selections, a unique OCR alignment may reopen a question only when the intervening text still belongs to the same source positions. Each part gets its word bounds projected into the current placement. Without slots both parts share the clipped placement. A join requires matching origin, evidence and bold state and intact continuation targets. It inserts one space unless the first block is tight or boundary whitespace exists. The result must fit 1 MiB.

`undo` and `redo` each operate on one transaction. `edit`, `accept`, `undo` and `redo` return `{version,committed:true,refresh_required}`. Invalidate cached pages, hits and review selections. The session retains the projection checked under the write lock. Later changes by other writers are visible after `refresh`. A subsequent write from an old revision will fail. If `refresh_required` is true the write succeeded but the session could not adopt its projection. Only `refresh` can resume this session. Never resend that write.

## Failures and lost acknowledgements

A framing or decoding failure has a null ID. A dispatched request keeps its ID. `stale` can mean the revision differs from the open projection or a write found a newer projection on disk. `mark`, `accept` and `inspection` also check `mark_revision`. Only `inspection` checks the inspection stamp.

Pins prevent conflicting writes. Repeating a bookmark or inspection status publishes a new stamp. Bookmarks, inspections and asset availability can change independently of text history.

| `error.code` | Outcome and handling |
| --- | --- |
| `invalid_request`, `request_too_large`, `truncated_request` | `not_committed`, `id:null`. Check object shape, integer ID, size and final LF. A short unterminated line is detected at EOF. |
| `stale` | `not_committed`. Refresh and compare the user's draft with the new projection. |
| `busy` | `not_committed`. Wait for the project lock and check pins before retrying. |
| `marks_changed` | `not_committed`. Reload the plan and check the current bookmarks. |
| `inspections_changed` | `not_committed`. The plan ID, pair eligibility, pair ID or stamp failed validation. Reload with `include_alignment:true` and inspect the current pair before retrying. |
| `unsupported_reading` | `not_committed`. The hold applies to Markdown even for a single page, review plans, inspection writes, marks and acceptance. Private page inspection and history remain available. Import `source.pdf` as a new project and keep the old project for comparison. |
| `invalid_edit` | `not_committed`. Check the current target, text, geometry and change sequence. |
| `rejected` | `not_committed`. Check the requested page, source, selection, assets, plan and edition. A damaged inspection file can also block a status write. |
| `refresh_required` | `not_committed` for this request. Refresh and verify the same project. A failed refresh leaves the session blocked, including `snapshot`. |
| `not_durable` | `committed`. Publication succeeded and final sync or confirmation failed. `kind` identifies the published token in `value` as `revision`, `mark_revision` or `stamp`. The session blocks. Reopen and verify before continuing. |
| `response_too_large` | `unknown`. The worker could not encode the complete reply within the cap. It returns a failure with the reply ID. Reconcile any write before proceeding. |

On timeout, broken pipe, partial reply or lost acknowledgement, stop sending writes. Preserve the prior pins and user draft. If the stream is synchronized, send `refresh`. Otherwise settle the old process and start a new session with `snapshot`. Verify the project and source, compare the revision and reread the affected blocks. Reload the plan with the same options. Check actual bookmarks and their stamp. For an inspection, compare `inspections.stamp` and the `reviewed` value for the original `pair_id`. A missing entry leaves the outcome uncertain. A changed token alone cannot identify the author. Resolve ambiguity with the user before issuing a new write.

## Desktop host boundary

Keep path selection and process launch in the trusted host. Pass paths as arguments. Session messages grant no paths. Treat PDF text, Markdown, links, filenames, images and saved review data as untrusted content. Disable active markup and automatic external loads. Keep raw evidence and project history under CLI control. Avoid logging document-bearing lines.

| Work outside the session | Separate invocation |
| --- | --- |
| Import or check local engines | `librarian rip source.pdf --output draft.librarian` or `librarian studio doctor` |
| Stage an image | `librarian studio image draft.librarian replacement.png --revision REV` returns `{asset,version}`. The optional pin checks the current revision under the project lock before staging. Use `asset` in a subsequent edit pinned to that revision. Staging alone leaves history unchanged. For a stream, replace the image path with `--stdin` and pipe the bytes of a single PNG or JPEG, up to 64 MiB. The command waits for end of input. A path and `--stdin` are mutually exclusive. With job errors enabled, `not_durable` means the PNG was installed but final checks failed. Inspect the asset before trying again. Staging alone creates no history record. |
| Reread or produce a cleanup edition | `librarian studio reread` or `librarian studio clean`. Start a new session for a different project or edition path. |
| Prepare a patch without committing or apply a patch file | `librarian studio template`, `studio select` or `studio apply` under `librarian`. |
| Write a PNG or publish an edition | `librarian studio preview draft.librarian --page 1 --output page.png` or `librarian studio export draft.librarian --revision R --output edition` |

Pass the displayed revision to `export` so a mismatch on open stops publication. Export uses no disk cache for source crops. It reuses one rendered page in memory. A single crop on a raster page can use a smaller bitmap when the overlay survey is complete and empty and the map reports no native text, links, rules, fills or drawings. Add `--no-cache` to `export` to drop the page after each crop.
