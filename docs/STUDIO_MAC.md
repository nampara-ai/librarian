# Librarian Studio on Mac

Use the standard **Librarian Studio** app on an Apple silicon Mac with macOS 14 or later. It works on one project at a time. The PDF stays unchanged. Save corrections in the project and export a separate Markdown edition. You do not need a model to import, read scans, edit, review or export.

The window shows **Verifying local resources** while Studio checks its bundled files. **Opening workspace** appears while the local editor loads. You can drop one PDF or project during startup. Studio waits for the editor to connect before offering the file. If the editor fails to open, use **Reload workspace** to retry. A failed resource check stops launch.

## From PDF to finished copy

1. Choose **Open PDF** or drop one PDF on the window. To resume work, open the `.librarian` project instead. Opening the PDF again starts a new project.
2. Check **Pages** and **Source findings**. For scans or missing text, use **Reread** before editing. Choose **Open project** in the result to work on the new reading.
3. Use **Compare** to check saved page text against the PDF. Switch to **Edit** to correct blocks in the inspector and save each one. Use **Review changes** for alternative readings. **Clean with AI** creates an optional proposal. Accepting a choice saves the correction.
4. Check **Markdown**, then **Export**. Verify the edition and inspect its text and images before sharing.

**Keep sensitive material in approved storage.** `raw.md` is unreviewed internal evidence. Covered text can appear in searches, previews, model requests and exports. Removing a block leaves the source intact. Inspect `receipt.json` even for **Text only**. It can reveal the source digest, sensitive page numbers and word positions involved in hyphen changes.

## Open and locate files

| Task | Where to go |
| --- | --- |
| Find an automatic import | **File → Show project in Finder** or the folder at the bottom of the left rail. Projects go in `~/Library/Application Support/com.nampara.librarian.studio/Projects/`. Studio adds a suffix if the name is taken. |
| Choose where to import | **Choose import destination…** or **File → Import PDF to…**. Choose a PDF, then a new `.librarian` name and location. For a separate copy of visible text if verification fails, select **Try private OCR if Studio can’t verify the text**. Choose **Create**. Both choices apply to one import. |
| Resume | **Open project** opens a project package or folder. The top bar shows the active project above its source PDF. Copies share the source name. Check the project before editing. If the project folder or its map has been replaced, preserve your draft and reopen the intended copy. Finder also accepts **Open With → Librarian Studio** for PDFs and projects. Drop one PDF or project at a time. |
| Switch projects | Use the folder beside the document name or **Document actions**. The start screen and open menu offer recent projects from this session, up to four names. Use Finder to distinguish identical names. |
| Keep the evidence | Copy the entire project together. It contains `source.pdf`, the original `raw.md`, `blocks.json`, schemas and history. Keep any assets, marks, reread records and caches with it. Treat caches as document material. |

The default import reads the PDF text layer without running OCR. The project opens on success. The footer result link reopens the latest report while available. Check page, word, block and finding counts. For a destination dialog, choose an unused name in a writable location. Studio does not replace an existing item.

### Private review after a failed import

In **File → Import PDF to…**, the private OCR option starts off. When an ordinary import fails this text check, Studio can point you to this choice. Retrying requires a new import and your selection. Choose a location with appropriate access and backup settings. If Studio cannot verify the printed text or account for marks covering it, the same worker can read visible pages from its local copy. Studio never sends this job to a model service. Automatic import and **Scan from pixels…** do not enable this fallback.

The original import still fails. Studio reports how many pages had text, partial readings or no usable reading. A white rendering alone cannot establish that a page was intentionally blank. If a review was saved, **Show private files in Finder** selects a new folder alongside the requested project, for example `Packet.librarian.private-recovery`. If that folder already exists, choose a new project name. If you interrupted the job or the save could not be confirmed, check the destination before retrying.

Open `REVIEW.txt` to find pages with text, fragments, holds or failures. Compare `recovery.json` and any numbered Markdown and word files with the original PDF. Forms, annotations and faint print can be missing. The files can contain sensitive material. Keep them private. They are unverified readings and cannot serve as an editable project or an approved edition.

**Reading on hold** can appear when an older project uses unsupported source words. Studio opens Source for private inspection. Review, Reread, cleaning and export cannot proceed. Import the project’s `source.pdf` as a new project. Keep the original project and its journal to compare saved edits. The new import does not carry them over.

## Navigate and compare

Click a left rail button to open or collapse its panel. **Hide panel** frees space. Use the inspector button for the right panel. In a narrow window, opening review can hide the inspector and vice versa.

| Panel | How to use it |
| --- | --- |
| Pages | Select a thumbnail. Labels distinguish native text, embedded or local OCR, image-only pages, findings and sensitive pages. Use the group arrows for long lists and **Current page** to return to its group. |
| Page blocks | Filter the current page. Switch **Reading content** to **All layers and removed** to find running matter, hidden material or a removed block. Select a row to inspect it. |
| Browse sections | **View → Sections** (⌘J). Filter by heading text. Return or ↓ focuses a result. ↑ and ↓ move between titles. Return jumps to that block. Numbers are PDF pages. Green dots mark edited headings. Click a title above the list to jump to an enclosing section. This path follows the selection or the first visible block on the page. Saved changes can alter both the list and the path. |
| Find text | Enter literal text and press Return or click search. **Hidden** and **Removed** expand the scope. Choose a result to go to the block or table cell in Edit. If you save a draft on the way, choose the match again in the refreshed list. Saving can move the text. Use the group arrows for more matches. |
| Source findings | Open an entry to inspect the PDF. Check redaction marks, covered words, incomplete surveys and signature fields. A field does not establish a valid signature. No findings does not establish safe disclosure. |
| Review changes | Compare proposed readings with the PDF, record decisions or apply changes. |

**Compare** shows the original PDF on the left and saved text for the same page on the right. Choose **Read** or **Transcript**. Turn the page to update both panes. Choose **Retry page text** if loading fails. The page preview omits joins across pages. Check **Markdown** for continuous text. Opening the inspector switches to **Source**.

**Edit** approximates the saved layout. **Blocks** toggles boundaries. **Source** shows the original PDF with the text in its original position. Drag to pan in Source. **Markdown** provides a read-only preview of saved project text. Switch between **Show transcript** and **Show reading copy**. **Copy** selects and copies the preview. If prompted, press ⌘C. Export if the full preview is unavailable.

Below the page, use the arrows or enter a page number starting at 1 and press Return. Escape restores the current number. Use minus, plus, **Fit page** or **Fit width**. The percentage menu also offers 50%, 75%, 100%, 125%, 150%, 200%, 300% and 400%.

## Edit a block

In **Edit**, choose **Select and place** and click a block. Option-click cycles overlapping blocks. Double-click to focus the editor. With nothing selected, the inspector shows page dimensions and block counts.

| Inspector control | What changes |
| --- | --- |
| Block text | Correct the wording. Removed blocks and some evidence or background text are read only. Text fields and insertions must fit 1 MiB in UTF-8 without null characters. |
| Role and Level | Choose Title, Heading, Paragraph, List item, Code, Caption, Footnote, Header, Footer or Page number. Heading levels run from 1 to 6. Changing structure resets continuation. Header, Footer and Page number become running matter. Other choices move to content. |
| Cell text | Selecting the table alone leaves the cell editor empty. Click a cell, choose **Select first cell**, or enter **Row** and **Column** starting at 1 and press Return or choose **Go**. Any address in a merged cell selects its full range. Check the range and position above the text. **Previous cell** and **Next cell** follow row order and visit each merged cell once. From the editor, Shift-Tab reaches the previous button and Tab reaches the next when available. Save or discard edits before changing cells. A teal outline marks the selected cell. In Edit, Studio uses the source column widths and row heights when it can recover them. Otherwise it divides that axis evenly. Printed symbols appear as source crops in the working table and illustrated reading copy. The inspector shows the OCR text. Moving or resizing the table keeps the source crops. Check the original before replacing its OCR text. A saved change to that cell replaces the image with the new text. |
| Raised or lowered digits | If a note touches other digits in a cell, **Saved reading** shows its position. For a single short numeric note you may also see **Raised 17** or a similar label. Choose **Edit plain text** or Tab into the field to see the adjoining digits on one line. Retyping a note, even with the same digits, can remove its position. Check the warning before saving. |
| Compare with PDF… | Select the edited reference using **Check reference**. Compare the saved text and first extraction with the PDF detail, when available. The detail uses the original word locations even if the table moved. Cancel keeps the current reading. Finish or cancel a pending crop and save or discard draft changes first. Restore replaces the entire selected cell with its first extraction, including the measured formatting. Other edits stay in place. You can undo the restoration. Projects containing this new operation require an updated reader. |
| Trace cell | With one cell selected in **Edit**, click **Trace cell** to see its saved text, linked headings, row label and any suggested amount. A solid green outline marks the selected cell. Dashed blue outlines mark related cells on the page where their positions are available. Select a related cell to jump to it. Check inferred links, amount parts and saved edits against the PDF. A source box still marks the original print after an edit. Save or discard a draft before tracing. **Hide trace** closes the panel. |
| Alternative text and Image source | Describe the picture. **Choose replacement…** stages a PNG or JPEG. Studio opens the selected file once and passes that open file to the local reader. If the file changes while the reader takes its copy, select it again. Use **Cancel replacement** or **Save**. **Crop from PDF…** lets you move, resize or redraw the source rectangle. Crop and placement fields show up to three decimal places. Hold the pointer over an untouched field for its full value. Changing one coordinate preserves the others. Choose **Cancel** or **Apply crop**. Confirm before replacing an attachment. A new image source moves the picture to content. An automatically inherited description follows a corrected figure label or title. Removing the caption or replacing the picture clears that inherited description. Check any description you entered yourself against the new image. |
| Placement and order | Set **X**, **Y**, **Width** and **Height** in points from the top left. Keep a positive size inside the page. **Page position** counts live blocks across all layers, starting at 1. Moving a block does not change its source or set its reading order. |
| Source and evidence | Check origin, evidence, word count, block ID and any crop coordinates. The saved preview may show a region, attachment or full page. **Show source words** locates available words in Source. |
| Block actions | Save or discard pending edits first. **Remove block…** asks before removing the entire block, including all cells of a table. |

**Save** commits the inspector changes together. **Discard** resets unsaved fields. When leaving a changed block, choose **Save block**, **Discard** or **Cancel** to stay. A new edit after undo replaces the redo history.

Hover over a project history arrow to see the next edit and its page. A table edit also shows its row and column. Review marks and inspections have separate histories. Check the confirmation before reversing a group of edits, an edit on another page or an edit just after a review action.

Use **Draw image from PDF** for a new picture. Draw a rectangle or enter its coordinates. Choose **Add image** and confirm. The picture starts at the same position as its source. Existing blocks stay in place. Use **Crop from PDF…** and **Apply crop** to change an existing picture’s source.

Both tools accept **X**, **Y**, **Width** and **Height** in PDF points from the top left. Tab between fields. Fractions are allowed. Keep the rectangle on the page and each dimension at least 0.001 pt. Return submits valid values or focuses the first invalid field. Escape cancels.

**Direct page changes save separately.** Drag a selected block or its handles to move or resize it. Release to submit. For **Add text** or **Add image from file**, draw a box or choose **Center on page**. Enter a paragraph and choose **Insert**, or select a PNG or JPEG. Canceling entered text asks whether to discard it. Use project undo for saved placements, insertions, crops and removals.

## Reread a PDF

Choose **Reread** or **File → OCR or Structure…**. Choose **All pages**, **Current page** or **Selected pages**. Use the PDF page numbers starting at 1. They can differ from the printed numbers. Enter pages and ranges separated by commas. For example, `3, 5–8, 7` selects five pages. The list accepts up to 4,096 characters and 2,000 distinct pages.

| Mode | Effect in the new project |
| --- | --- |
| Focused | Check gaps, list markers and suspect text. Start here for mixed pages. |
| Missing | Read gaps only. |
| All unread image regions | Make a wider pass through unread images. |
| Selective | Run Apple Vision on likely text in unread images. Some images may remain unread. |
| Structure | Infer layout and tables from existing words and page images. This does no OCR. Check reading order and cell boundaries. The option requires the installed local layout and table models. |
| Scan | Replace text, links and bookmarks on the selected pages with a new reading from visible print. Choose specific pages. Scanning cannot certify redaction. |

Under **Advanced options**, choose **English**, **Detect language** or **Fast English** for Apple Vision. Fast English may miss detail. Check the selected reader before running. The app can remember a previous choice or select **Detect language** for a project that used it earlier. **Results cache** offers **Reuse saved results**, **Run again and save results** or **Neither reuse nor save** when supported. Disabling reuse keeps earlier results. A service with a bearer token always skips the decision cache. In that case **OCR cache** appears only when additional OCR is on. The new edition and its review still record the model results. Selective and Structure run without the cache. Structure has no reader setting.

Choose **Review plan…**. Check the PDF pages, regions or layout work, list markers and protected pages. A plan reads the project without running inference or writing a new project. **Change settings…** returns to the selection. Short lists have a button for each page. Choose one to see the original scan. For any listed page, enter its number and choose **Show page in original**. Reopen **Reread** on the same revision to return to the selection. Review the plan again. Changing the page in the viewer does not change the submitted selection.

A reread skips pages with edit history, even after Undo. Selective, Structure and Scan also protect pages with covered text, redactions or incomplete annotation checks. A scan stops if any selected page is protected. Reselect eligible pages. A link to the next page can affect a page outside the selection. If a protected link would have to change, keep the original and resolve the conflict before trying again.

Choose **Save new project…** for Structure, **Save scanned copy…** for Scan or **Create OCR copy…** for the other modes. Use a new destination. Studio keeps the `.librarian` extension when you rename the copy. The copy retains the full PDF and can include sensitive material from before edits. The saving step includes verification. If Studio can only locate the output folder after an interrupted job, use Finder to inspect it. A folder alone does not establish success.

In the result, check the processed and skipped pages, removed joins and scans without text. Select **Open project**, choose a page button or enter a listed page and select **Open page in copy**. Studio checks the saved source, revision and page count when it first opens the result. Check new words, replacements and conflicts against Source. Cached results can eliminate new OCR calls.

In **Clean with AI**, **Additional OCR** also offers **Off** to use existing readings. Studio starts there when local words are present or Focused has no eligible pages. Selective and Structure are separate passes. Open the new project before cleaning it.

## Check this installation

Select **Librarian Studio → System check…** before opening a document or from an open project. Studio tries to load PDFium and lists installed helpers. An installed Apple Vision helper or GGUF engine still needs a real document or model to test it. This check runs without contacting a model service.

## Optional local model comparison

Open **Local models** or click the selected model name. The same controls appear in **Clean with AI**. A selection takes effect immediately for this session. **Done** closes settings. Canceling a later operation does not undo a model selection. **Forget** clears the selection. Model files and saved results stay on disk.

At startup Studio checks the bundled Runtime against `SHA256SUMS` and `build.json`. The installed tools determine which local methods appear. Rank-only includes `librarian-rank` alone for inference. It compares readings through a local pipe using **Likelihood**. Service settings are unavailable.

Verify the external GGUF against its approved SHA-256 before first use. **Choose GGUF…** appears when a local engine is bundled. Selecting a file checks its extension. Startup and selection leave the weights untested. Cleaning can fingerprint the weights and executable for decision reuse. The scorer checks the GGUF header when it starts. The app requests two threads.

### Local model service dialog

In the full build, **Local service…** uses an existing service. The footer changes from **On this Mac** to **Local service selected**. Cleaning sends excerpts to that listener. It can log or forward them, even on loopback. A private network address can be another machine. For Mac-only work, do not select a network service.

| Field | Entry |
| --- | --- |
| Endpoint | Use a protected absolute `unix:///` socket path or a numeric loopback address over HTTP or HTTPS. HTTP is unencrypted. Private IPv4 and unique-local IPv6 require HTTPS. Bracket IPv6. TCP permits a port from 1 to 65535 and an optional `/v1` path. Do not enter a hostname or credentials in the address. |
| Model ID and Revision | Enter the service's model ID. Revision is optional, up to 256 UTF-8 bytes. Change it when weights change. |
| Profile | Choose Portable, Structured or Scored to match service capabilities. |
| Additional CA | For HTTPS, use **Choose…** for an approved PEM certificate bundle or **Remove** for standard trust roots only. The certificate must cover the IP address. |
| Bearer token | Enter a visible ASCII token without spaces each time or explicitly select **Connect without a token**. The token stays in memory. Changing the endpoint, certificate or token option clears the field. |

**Save** checks the entries. Studio contacts the service only when you start a task. **Cancel** leaves the previous choice. Confirm the service and document policy before sending excerpts.

### Create a proposal

Choose **Clean with AI**, check **Additional OCR** and expand **Advanced options**. Studio checks the Focused plan first. When there are no eligible pages, Focused is unavailable. Other OCR modes remain available. If Studio cannot confirm a plan, it may offer **Use existing text**. This keeps OCR off for the proposal. Check for missing text before sharing it. For selected pages, create an OCR copy first, open that project and choose **Off**. **Comparison** appears for a GGUF with several available methods. Rank-only uses **Likelihood** automatically. A service uses its saved profile.

| Method | Tradeoff |
| --- | --- |
| Likelihood | The local ranker scores both supplied readings in context without generating replacement prose. Scores are not accuracy percentages. |
| Portable | Chat choices must agree across choice orders. Does not require token scores. |
| Scored | Requires token log probabilities. Close results need review. |
| Structured | Requires strict JSON Schema responses. The model can abstain. |

Select **Choose destination…**. At **Check this document before continuing**, check flagged pages and any service destination. **Cancel** if unauthorized. For flagged exports and proposals, **Continue** allows one internal copy. Model requests can include protected text. The override provides no redaction or access control.

Save the proposal in a new folder such as `Name — Proposal`. Additional OCR creates a separate project beside it named after the output with `.read.librarian` appended. Use **Review** in the result to open the correct project with the edition attached. Without additional OCR, review against the original project.

**Open at cleanup** counts questions in this run that had no Keep or Later mark when the proposal was made. It includes suggestions. The open, Keep and Later counts cover all questions in scope, including manual checks. **Human assessment** counts questions classified for a person to check, including manual checks and decisions left for later. The groups can overlap. In Review, **Open** uses current marks. A suggestion changes the project only when you apply it.

Check suggested changes, unchanged readings, unresolved spans, invalid answers and abstentions. Marked and manual-only questions skip inference. Zero new requests can mean cached answers or no eligible choices.

## Review and apply readings

Open **Review changes** with or without a proposal. To reopen a proposal, open its matching project and choose **Document actions → Attach review edition…**. Select the edition folder. A mismatch can leave only the current review sheet available.

The header separates open questions, kept readings and deferred decisions. Studio opens the first available group in this order — **Open**, **To inspect**, **Later**, then the full list of questions or evidence. The bar counts inspections of eligible OCR pairs. **Unresolved** keeps the full evidence list, including inspected and view-only readings. A zero in **Open** says only that every current question has a mark.

1. Filter by **All questions**, **Open**, **Recommendations**, **Held for review**, **Manual checks**, **Human assessment**, **Kept**, **Later**, **To inspect**, **Unresolved**, **Unaligned** when available or **Already present**. Categories can overlap. **Prev** and **Next** page through up to 24 cards at a time.
2. Choose **Inspect**. A dashed outline indicates keyboard focus. The blue highlight appears when Studio has located the reading in the PDF. Check the PDF words, context, reason and **Full readings** if shown. Compare **Current** with **Proposed**. Check the current mark and the assessment at cleanup. When the proposal records it, the assessment shows whether the comparison was new or reused at cleanup. Held for review shows model preferences with no current human mark. Find marked questions under Kept or Later. These remain separate from recommendations. Changing filters, switching question pages or saving a mark clears the previous word magnification. Inspect the next question to see its source.
3. Check unresolved and unaligned readings against the PDF. Compare **Extracted text** with **Alternative** or **Other OCR**. **Page shown** confirms the location. An unaligned reading lacks a reliable match to editable text. **Retry location** lets you try to locate it again. Some unaligned items may have no card. Correct the block in **Edit** if needed. Already present readings need no acceptance.
4. **Matches** leaves any single-page view and groups questions with the same source, review category and pair of readings. Clear unrelated checks first. Inspect each occurrence before checking it. **Back to all questions** leaves the group.

| Action | Effect |
| --- | --- |
| Page N | Show only editing questions from the displayed page. If the current filter has no questions there, the list opens on **All questions** for that page. Changing the filter keeps the page fixed. You can turn to another page of the PDF for context without losing your place. Choose its page button to move the list too. After saving an edit, Studio rebuilds the questions for the chosen page, even if none remain. It clears checks and selection. Filters that depend on previous guidance return to **Open**. |
| All pages | Return to your document filter and position. After an edit, the document list opens near the chosen page in the rebuilt filter. Inspect the word again to make a decision. To check the edition with OCR, choose **Held for review** or **Manual checks** in the document list when eligible questions are present. |
| Compare print | On a located, unmarked disagreement about digit 1 and lowercase L, check the disputed word against possible examples from the same page. Marks in the margins show where to look for each word. The smaller line gives context. **Enlarge words** changes the scale of all examples together. Leave the question open if the print is inconclusive. No decision is saved by looking. |
| Mark inspected or Reopen | After inspecting both readings against the source, save or clear the inspection. Neither action changes the text or accepts an alternative. Editing the block can require another inspection. |
| Keep or Later | Immediately saves a mark and leaves the text intact. Both block acceptance and further model comparison for that question. Neither prevents manual edits. Use **Clear mark** to reconsider. |
| Accept | Saves one located, unmarked alternative as a project revision. If other choices are checked, accepting just this one clears them after confirmation. |
| Include in checked set or Check & next | Selects without saving text. **Check & next** skips marked and checked questions in this filter. In single-page view it stops at the end of the page. Press Return once per reading when the button has focus. **Reset** clears the temporary set. **Reset here** clears only checks in this page and filter. |
| Accept checked | In the document view, confirm the total across all filters, including choices outside the visible list. Studio applies them together as one revision. In single-page view both accept actions are unavailable while any checks fall outside this page and filter. Go back to **All pages** to review those checks before accepting. |

The **OCR pairs** counter measures inspections across the document. It counts only pairs eligible for inspection. It does not count editing questions.

Without an attached edition, Studio can update just the marks after a confirmed save. With an edition attached, it reloads the review because clearing a mark can reveal a recommendation. A new project revision drops attached guidance. Finish comparing related choices before accepting. Refreshing or reopening can clear pending selections. Run cleaning again for guidance on the new revision. An empty review list does not rule out missing text.

### Check held and manual readings against the PDF

A **Possible raised mark** in **Unresolved** pairs a small raised symbol in the hidden text with an OCR reading of one to three digits. Inspect the surrounding words in the PDF before editing. Studio keeps both readings outside automatic decisions. If the original cannot highlight every source word, Studio leaves review actions unavailable. After saving a draft, reselect the reading on the refreshed sheet.

On an attached edition, open **Held for review** for model preferences that need inspection. Choose **Manual checks** for unmarked questions the edition reserved for a person. **Human assessment** also lists items outside these two checks. Numbers and ambiguous readings still need a person to compare the print. Checking one group preserves the other group’s evidence until the sheet changes. When both readers locate the same word and disagree, select **Inspect OCR disagreement** for a single conflict or **Next OCR disagreement** to cycle through several. This moves to the source without checking a box or editing the document.

Choose **macOS Vision** or **Paddle OCR** to check eligible words on this Mac. Run both to compare their findings on the same cards. Paddle requires a kit with its text models. Studio checks the kit before the first Paddle pass. It never downloads a reader or switches readers on your behalf.

Select **System check** to see which files are present. A missing Paddle reader leaves Vision available. Studio shows the number of pages each reader checked. You can stop the check. If no pages qualify, Studio skips OCR. The check creates no new project or edition.

Each card shows whether OCR matched the proposed word or the current word, found a third reading, could not locate the word, or found ambiguous evidence. A third reading appears when it fits the detail limit. The model preference stays separate. A missing or ambiguous comparison cannot confirm either choice. Fresh OCR may repeat the same error, particularly if you choose the same reader twice. Two matching readings can still be wrong. Select **Inspect** to see the printed word before deciding.

The check leaves marks, checked choices and text unchanged. A changed project, edition or mark can invalidate the check. Refresh the review before retrying. The comparison disappears when you reload the sheet or save a decision.

While Studio checks the source, the counter shows the PDF page under inspection. Pages without relevant text can be skipped. Verifying a local model can take a moment even when all answers are cached. During export the count tracks candidate regions, including ones that turn out to be blank. Wait for the saved edition report before opening the result.

## Memory during export and cleaning

At the start of Export or Clean, the app can request a second local renderer for the embedded OCR check. This requires at least four active CPU cores, 8 GiB of physical memory, Low Power Mode off, a nominal or fair thermal state and no reported memory pressure. The worker uses one renderer for PDFs over 32 MiB or fewer than two pages to check. To limit renderer memory, run the same command in Terminal with `--audit-workers 1`.

## Export and verify

For a date or amount beside a raised note, compare the saved cell with the printed page. After a save, Undo or Redo, the inspector and export warning use the new revision. If Studio lists pages with uncertain table references, check them before agreeing to export. If the current warning list is unavailable, Studio blocks export on an uncertain reference. Refresh from disk to load the current list.

**Export Markdown** publishes the current saved revision without unapplied suggestions. Choose **Reading copy** for flowing paragraphs without running matter or **Transcript** for page markers and running matter. **Text only** skips image rendering and can omit form answers or other information visible only in pictures.

The OCR warning counts each page once if at least one unread image still needs recognition. **Export anyway…** saves the current revision’s output even if the text is incomplete. **Apple Vision first…** opens the OCR options. Check the new project and export from it separately.

Choose a new folder such as `Name — Markdown`. Keep `edition.md` beside `assets/` when present. `text.md` is the image-free copy. Text-only output contains just `text.md` and `receipt.json`. Check the report for pages needing OCR and sensitive pages. Inspect the actual files with **Show in Finder**.

After a successful export or clean, save the displayed receipt digest separately. Click the digest or focus it with the keyboard to select all 64 characters, then press **Command-C**. Reopen the result from the status bar while it is the last operation. **Verify** in that result checks the publication project and compares the receipt with the digest calculated by the writer before publication. For a combined reread and clean, Studio uses the new OCR project. For a separate check, choose **File → Verify edition…**, optionally enable **Also match the open project and replay any proposal**, then **Choose edition…** and open the folder. **Expected receipt digest** accepts a separately retained BLAKE3 digest of exactly 64 lowercase hexadecimal characters. Without it, the inventory is checked against the included receipt alone.

Read the file and byte counts, digest, project comparison and any proposal or mark status. If marks changed, review them and regenerate the proposal. A matching inventory does not establish authorship, transcription accuracy or permission to share.

## Interruptions and unsaved work

If a later drawing may cover text, Studio checks the original page before normal output. For `cover_budget`, inspect the reported page privately. Keep any copy that exposes the underlying text private.

| Alert or condition | What to do |
| --- | --- |
| Busy or stopping | Watch the phase, counts or elapsed time. **Stop** requests cancellation. Wait for the result before switching or quitting. A job can finish first. For reread, clean or export, check the result in the footer. Stopping image selection can leave an unused asset. Inspect the selected block and its draft before saving. |
| Folder or block map replaced | Keep the draft. Use **Open project** to select the intended copy. Recover drafts checks the folder, map and revision before offering to restore fields. |
| Image storage unconfirmed | The PNG may be in the project. No block was changed by staging it. Reopen the intended project and inspect the image before retrying. |
| Critical memory pressure during a GGUF job | Studio requests a stop if macOS signals critical pressure. Check the destination before retrying. Close other applications or use smaller weights. |
| Incomplete report or failed operation | Check the source, settings, revision and destination. A folder alone is not proof of completion. Inspect any saved project and verify any edition. If combined cleaning left a usable OCR project, open it and retry with **Additional OCR → Off** and a new destination. |
| Refresh required or uncertain save | Check the saved revision before retrying. Use **Refresh from disk** in the status bar or press ⌘R. In **Check the last save**, choose **Keep draft and reopen**, **Discard and reopen** or **Cancel**. Compare the saved revision before editing again. If the source changed, reopen it explicitly. |
| Recover drafts | Choose **Recover drafts…** in the status bar or the File menu. Check the project, page and revision. Use **Next**, **Open saved project**, **Restore fields** or **Edit insertion** as offered. Check restored values and save or insert explicitly. If the revision or fields no longer match, copy needed values manually. **Close** leaves the draft waiting. **Discard** asks for confirmation. |
| Damaged image or unavailable preview | Check the project assets and original PDF. Refresh before selecting a replacement. If word coordinates exceed the display limit, compare the page directly. |
| The document view stopped | Choose **Reload workspace**. Reopen the project, check the last save and inspect any job destination. Only the last draft received by the app may be available. Select the model again if needed. |
| Librarian Studio cannot start | Read the reason and choose **Quit**. Replace the entire app from verified media for the same edition. Keep your projects and libraries. |

**Drafts only last for the session.** Recovery holds unsaved block fields or text insertions in memory only. Explicit retention stops at 12 waiting drafts. Remove a retained draft before keeping another. Copy important fields to approved storage if retention fails. Closing the window requests quit. **Keep editing** returns to work. **Discard and quit** loses unsaved and retained drafts. Saved revisions stay on disk. Use **Close project** to return to the start screen without quitting.

## Menus and shortcuts

| Menu or context | Commands and shortcuts |
| --- | --- |
| Librarian Studio | About Librarian Studio, Hide Librarian Studio ⌘H, Quit Librarian Studio ⌘Q, Local models ⌘Comma, System check |
| File | Open PDF ⌘O, Open project ⇧⌘O, Import PDF to, Show project in Finder, Save block ⌘S, Recover drafts, Read with OCR, Clean with AI, Export Markdown ⌘E, Verify edition, Close project ⌘W |
| Edit | Undo ⌘Z, Redo ⇧⌘Z, Cut ⌘X, Copy ⌘C, Paste ⌘V, Select All ⌘A, Find in document ⌘F |
| Edit project history | Undo project change ⌥⌘Z, Redo project change ⇧⌥⌘Z. The toolbar arrows also step through revisions. Text fields have their own undo history. |
| View | Go to page ⌘G, Sections ⌘J, Toggle inspector ⇧⌘I, Actual size ⌘1, Fit page ⌘0, Zoom in ⌘=, Zoom out ⌘−, Refresh from disk ⌘R |
| Window and Help | Minimize ⌘M, Zoom, Studio guide ⇧⌘/ |
| Page | Page Up and Page Down outside fields and buttons. Hold Space and drag, use Pan or middle-drag. Escape cancels placement. ⌘Return saves from an inspector field. |
| Pop-up menus and setup | Up and Down move through pop-up commands. Escape dismisses the menu. Tab and Shift-Tab move through setup controls. |

## Packaging and transferring Studio

Use a trusted local build. Both Studio packagers run the staged CLI during packaging. Finish the Cargo build before packaging and keep the inputs unchanged. `--binary target/release/librarian-studio` can share a hard link with a file in `release/deps`. The packager copies the bytes to a new file before changing permissions or signing. This exception applies only to the CLI input. Do not use symbolic links in the input path.

**Choose the offline readers.** Both `tools/package_studio.py` and `tools/package_workbench.py` accept `--paddle-engines PATH` for base Paddle OCR. Point it at the prepared `engines` directory. To include extra readers, add `--paddle-reader NAME` once per reader. Choices are `quick`, `cyrillic`, `arabic`, `devanagari`, `korean`, `thai`, `tamil`, `telugu` and `greek`. For example, `--paddle-reader quick --paddle-reader thai` adds `rec-quick` and `rec-thai`. Each folder includes `inference.onnx`, `inference.yml` and `manifest.json`. The packager checks each requested pair against the release pins. Extra readers can change a transcription. Check `paddle` in `build.json` and `ocr.paddle.optional_readers` in `studio doctor` against the installation used for qualification. The 512 MiB limit covers the whole runtime.

Both packagers omit structure models by default. Add `--structure-engines PATH` to bundle ONNX Runtime and the layout and table models from the unmodified `engines` directory prepared by `librarian engines install --structure`. Add `--paddle-engines PATH` alone or alongside that option for the PP-OCRv6 small text detector and recognizer. Point it at the unmodified `engines` directory from `librarian engines install`. The kit includes one shared ONNX Runtime. For a second reading of held words, use `studio check-held PROJECT --edition EDITION --reader paddle`. The check makes no edits.

Both packagers default to ad hoc signing (`--identity -`). This does not identify a publisher. To sign with a certificate, pass `--identity` with a signing identity available to `codesign` on the build Mac. The packagers verify signatures and check that the signed runtime components and, for the app build, the app use the same leaf certificate. Neither packager requests a signing timestamp or notarizes the result.

From a trusted installation on macOS or Linux, run `librarian studio verify-kit KIT --sha256 HASH`. For a standalone kit use the directory with `SHA256SUMS`. For a Mac app use `Librarian Studio.app/Contents/Resources/Runtime`. Supply the approved SHA-256 of `SHA256SUMS` from an independent record. A digest obtained from the incoming folder only describes that folder. The verifier reads the files without running the copied CLI. Check the full app signature, publisher, external models and licenses separately.

Transfer the entire `.app` bundle or standalone runtime directory without changing its contents or executable permissions. Verify the source of the build independently. A successful check on the build Mac does not establish that Gatekeeper will allow the transferred copy to open. If macOS blocks it, obtain a build approved for the destination Mac rather than disabling security checks.

## Technical references

See [project files and evidence](PDF_STUDIO.md#keep-the-source-and-history-together), [model comparisons](PDF_STUDIO.md#interpret-the-comparison), [edition coverage](PDF_STUDIO.md#export-and-check-coverage) and [offline kit verification](STUDIO_OFFLINE.md#copy-and-verify). The terminal desk uses a different set of shortcuts.
