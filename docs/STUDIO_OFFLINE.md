# PDF Studio on a disconnected Mac

Use an Apple Silicon Mac running macOS 14 or later for the local model tools. Disconnect network interfaces before handling documents. Use a private local account and storage outside synced folders. The restricted `librarian` program offers `rip` and `studio`. It opens no library or provider profile. Legacy parsing jobs and copyediting queues stay separate. Operators need no developer tools, source checkout or downloads.

## Request the complete kit

You can use the [Mac app](STUDIO_MAC.md) or the terminal program. Keep operator-supplied GGUF files and projects outside the app bundle. The default app can also use a service you select. Leave that option off on standalone machines.

For the **rank-only kit**, request `librarian-rank` as the sole GGUF tool. The Mac app and terminal desk use a separately approved local GGUF for likelihood comparisons. The CLI omits service arguments (`--endpoint`, `--model`, `--service-revision`, `--ca`, `--use-local-token`) and executable overrides (`--ranker`, `--llama-server`). The kit includes no model server and has no HTTP model path. Maintain physical and network isolation. Verify the packaging source and contents through an independent trusted channel.

Ask the distributor for the following folders on approved media. The examples use `/Volumes/Kit` and the filenames below. Match the GGUF tools to the package you requested. For bundled tools check `inference.revision` in `build.json` against the approved llama.cpp build, here b10470 at `34af94cd9ab277632e27caeec2d41de2fd091b31`. If you skip GGUF comparisons, omit the `Model/` transfer, GGUF checks and `model` assignment.

| Location | Contents to check |
| --- | --- |
| `Studio/` | `librarian`, `librarian-vision` for Apple Vision OCR, `engines/pdfium/lib/libpdfium.dylib`, PDFium manifest and licenses, `build.json`, `SHA256SUMS`, manuals and notices |
| `Studio/` with Paddle OCR | Check `paddle` in `build.json`. Under `engines/` expect `onnxruntime`, `det` and `rec`. Each folder has a manifest. Both model folders and any selected `rec-*` folders contain `inference.onnx` and `inference.yml`. |
| `Studio/` with structure models | Check `structure` in `build.json`. Under `engines/` expect `onnxruntime` and a `model.onnx` in each of `layout`, `table-encoder`, `table-decoder` and `table-boxes`. All five directories include `manifest.json`. |
| `Studio/` with rank-only inference | Require `librarian-rank` and reject a kit containing `llama-server`. Check the `rank_only` flag and the `inference.ranker` entry in `build.json`. |
| `Studio/` with chat and ranking tools | Expect both `librarian-rank` and `llama-server`. |
| `Studio/` with chat only | Expect `llama-server` alone. Skip the bundled likelihood commands. |
| `Studio/` without model tools | Neither GGUF executable is present. Use the extraction and review steps without a model, or select an approved internal service on a standard build. |
| `Model/` supplied by the operator | Qwen3 0.6B Q8_0 GGUF weights named `Qwen3-0.6B-Q8_0.gguf` here, the license for those weights as `LICENSE`, and any required notices. Check the source, revision and permitted use before transfer. |

Obtain the approved SHA-256 values for `Studio/SHA256SUMS` and any GGUF and license files through an independent trusted channel. Record the expected signer. Packaging signs the CLI, Vision worker, PDFium and any bundled ONNX Runtime library or GGUF tools without a timestamp. The default signature is ad hoc. It provides no publisher identity. Signature checks alone establish neither provenance nor notarization.

## Copy and verify

Use `--progress` with `studio export` to follow the source checks, candidate image regions and final save. Consume stderr and stdout concurrently. The [progress fields](PDF_STUDIO.md) distinguish a source page from a count of prepared images. Wait for the receipt before using the result.

On macOS the restricted executable also accepts `--watch-host` before `rip`, `studio recover`, `studio reread`, `studio check-held`, `studio check-numbers`, `studio clean` or `studio export`. The host gives the process the read end of a dedicated stdin pipe and keeps the only writer open without sending data. Close the writer to request cancellation. Do not inherit it in other children. An input byte, EOF or pipe failure stops work at a checkpoint. A running native call may finish first. Once publication has started, check the destination and receipt even if no reply arrived. A completed reread is a separate project and survives a stopped comparison. Once the host pipe closes, Studio suppresses error text on stderr. Add `--job-errors` to receive a failure code on stdout. Ordinary shell jobs and `studio session` keep their original stdin behavior.

In Terminal, run each step separately. Stop on any error or mismatch. Start with a new folder. Keep this Terminal open for the remaining examples.

```sh
umask 077
export PATH=/usr/bin:/bin
base="$HOME/StudioOffline"
mkdir "$base"
cd "$base"
ditto /Volumes/Kit/Studio Studio
ditto /Volumes/Kit/Model Model
shasum -a 256 Studio/SHA256SUMS Model/Qwen3-0.6B-Q8_0.gguf Model/LICENSE
```

If a separately trusted Studio installation is available, run the following check **from that installation** before you launch the copy. Set `trusted` to the approved executable and `pin` to the approved 64-digit hexadecimal digest of `Studio/SHA256SUMS`. Obtain both independently of the kit under inspection.

    "$trusted" studio verify-kit "$base/Studio" --sha256 "$pin"

Keep the copy in a private folder and leave its contents unchanged during the check. A separate trusted Linux build of the verifier can also inspect a Mac kit on a filesystem that preserves Mac paths and execute permissions. The remaining installation steps require macOS. Run once after transfer and again after any move or repair. Keep the JSON receipt with the installation record. It gives the approved inventory hash and totals for the payload, excluding `SHA256SUMS`. The verifier compares the exact inventory generated by the packager. It rejects linked and special files, extra folders, non-executable commands, changed bytes and missing entries. Limits are 256 KiB for the inventory, 64 KiB for `build.json`, 512 MiB for the remaining payload, 4,096 entries, 16 directory levels and 1,024 bytes per relative path. Keep operator-supplied GGUF files, receipts and operator notes outside this directory. If verification fails, stop and get a fresh copy from the distributor.

This check covers file contents at verification time. Check signer identity, model provenance and execution on the target machine separately.

Compare the model and license digests with the approved record. If you are verifying the kit manually, check the approved digest for `SHA256SUMS` before using it and check for unexpected files and links separately. `shasum` checks only listed files. For rank-only, check that `rank_only` and `cli_rank_only` are both true in `build.json`. Match `inference.ranker.sha256` to the `librarian-rank` entry in `SHA256SUMS`. Confirm `llama-server` is absent. Omit absent tools from the signature command.

```sh
(cd Studio && shasum -a 256 -c SHA256SUMS)
codesign --verify --strict --all-architectures Studio/librarian Studio/librarian-vision Studio/engines/pdfium/lib/libpdfium.dylib Studio/librarian-rank
codesign -dv --verbose=4 Studio/librarian
```

For a kit with structure models or Paddle OCR, also run `codesign --verify --strict --all-architectures Studio/engines/onnxruntime/lib/libonnxruntime.1.22.0.dylib`.

For a chat kit that includes `llama-server`, also run `codesign --verify --strict --all-architectures Studio/llama-server`. On a rank-only kit stop if this helper is present. Repeat the display command for each signed file and compare the signing details. If macOS blocks execution, request an approved package. Leave system protections enabled.

```sh
app="$base/Studio"
model="$base/Model/Qwen3-0.6B-Q8_0.gguf"
"$app/librarian" --help
"$app/librarian" studio doctor
```

Keep the executable folder intact. Doctor loads PDFium. Check that `rip_ready` is true and `pdfium.path` points to the verified copy. Check `ocr.apple.path` and the model tool paths. Doctor runs no OCR, inference or service trial.

For layout inference, check `structure.installed` and `structure.files`. A complete set reports `structure.status` as `present_not_run`. If the status is `missing` or `invalid`, inspect the file entries. `structure.loadable` stays `null`. `rip_ready` covers PDFium alone.

For rank-only, check that `rank_only`, `cli_rank_only`, `ranker.sibling_present` and `ranker.execute_bit` are true. Expect `disabled_rank_only` in `llama_server.status`. Check that `ranker.sibling_path` names the regular executable beside `librarian`.

Before opening the workspace, the Mac app checks Runtime files against `SHA256SUMS`, rejects links and unlisted files and checks tool permissions and `build.json`. It checks the app version, protocols, model mode and inference tool hashes. At **Librarian Studio cannot start**, read the reason and choose **Quit**. Replace the whole app from verified media for the same edition. Keep projects and libraries.

Check the external GGUF against its approved SHA-256 before first use. Startup and Doctor leave weights unchecked. Cleaning fingerprints the local executable and weights when it needs a model identity. The scorer checks the GGUF header at launch. Try a nonsensitive PDF and check for new calls. Cached decisions can skip inference.

## Make one edition

`studio export` and `studio clean` normally stop for redaction marks, covered words or incomplete annotation checks. Check `sensitive_pages` with `studio inspect`. `--sensitive-copy` allows one internal copy and permits cleaning requests to include protected text. It provides no redaction or access control.

Place `source.pdf` in `StudioOffline`. Use new destinations. Keep the whole project. For an existing project, skip `rip` and substitute its folder below.

```sh
"$app/librarian" rip source.pdf --ocr off --output raw.librarian
```

`--ocr off` is the default. It keeps embedded OCR. Treat `raw.librarian/raw.md` as unreviewed internal evidence. It can include covered text. A reading hold requires a fresh import from the original and independent comparison of saved edits. A clear status cannot authenticate an embedded layer.

### Private recovery

**Optional recovery during import.** For local review, try `librarian --json rip packet.pdf -o packet.librarian --recover-on-failure`. A failed check of covered text or a reading without visible support can start a private OCR pass on the same PDF snapshot. By default this uses the available local reader. To choose one, add `--reader`. With `--ocr off`, this choice applies only to recovery. The original PDF stays untouched.

The failed job **still fails**. Recovery never makes an editable project, approves a transcript, edits another import or counts as a completed job. Look under `failed[i].recovery`. If `status` is `saved`, inspect the new sibling folder (here `packet.librarian.private-recovery`) and its `recovery.json`. Its `totals` include every physical page. Even if all pages have words, compare the print before using any of them. Choose a restricted local folder before starting the import. The temporary PDF and any recovered text are sensitive. On Windows the output inherits access from its parent. Private review is a publication status and supplies no encryption or separate Windows access controls. If `status` is `saved_unconfirmed`, check the folder and its durability before retrying. A secondary failure reports `failed` and a short `code`. An absent recovery entry means no attempt was made.

For a folder, apply the same option to the normal folder command. Processing stays serial between PDFs. A separate `recover` phase can appear on the progress stream. With `--progress`, the final failure summary and private review receipts go to stdout even without `--json`. Drain both streams. If a redirected progress write stalls for ten seconds, the command can stop reporting progress and finalize the failure on stdout. A write already in progress may still reach the consumer. Folder imports need plain output directories. On Unix, a single explicit import with recovery can resolve a directory alias before it starts. Check the physical path in the receipt. The project name itself is never resolved through a link. A `destination` failure can also mean the path is reserved by another input or already occupied. Unrelated errors, existing projects, cancelled reads and failed publications do not request OCR. No existing folder is replaced or silently accepted. If a recovery folder already exists, choose a new destination or inspect the previous evidence separately. The overall exit code remains 1 for a failed job and 130 on interruption. With `--json --job-errors`, pass a single PDF. If recovery ran, the failure object on stdout can include `recovery` with a status and either counts (`totals`) or a short failure `code`. It omits paths, diagnostics and recovered text. The original error code and page, when known, describe the failed import. Interruption and progress errors take precedence and omit the receipt. If an ordinary single import with OCR off fails the visibility check, the job error can carry `private_ocr_retry: true`. This only suggests a separate opt-in attempt. No recovery has run.

Use `librarian studio recover source.pdf --page 7 -o private-check` for a separate comparison with the printed page. Restricted Studio uses its local readers. Tesseract and language pack selection require the full terminal command. [Private recovery from visible pages](PDF_STUDIO.md#private-recovery-from-visible-pages) describes the output and limits.

### Optional local rereads

In the terminal, **Reread locally → Selective** runs local OCR on unread image regions likely to contain text. Check for remaining gaps. **Reread locally → Structure** uses the optional models to infer layout and tables from existing words. It runs no OCR.

Run `"$app/librarian" studio reread raw.librarian --mode selective --plan-only` or substitute `--mode structure`. Omit `--reader` for Structure. Replace `--plan-only` with `--output copy.librarian` to save a new sibling project. Both modes skip protected and sensitive pages and keep them in the copy. Check `reread.json`.

### Check a suspect embedded layer

Neither kit needs a model or service for this check. Start with the project that uses the PDF text.

```sh
"$app/librarian" studio inspect raw.librarian
"$app/librarian" studio audit raw.librarian
```

The audit checks visible contrast at retained embedded OCR and hidden native word positions. `audit.held_pages` lists pages with suspect or uncertain support. An empty `audit.pages` means there was nothing to check. Even well-positioned text can be stale. If you suspect it, read the exact same PDF into a new project even if contrast passed.

```sh
"$app/librarian" rip source.pdf --ocr scan --reader vision --output scan.librarian
"$app/librarian" studio audit raw.librarian --against scan.librarian
"$app/librarian" studio audit raw.librarian --against scan.librarian --include-alignment
```

`scan` keeps the PDF but reads each rendered page without using PDF text, links or bookmarks. It does not inherit edits.

The ink check in `studio audit`, `studio clean` and `studio export` uses one renderer by default. Add `--audit-workers 2` to allow a second local process for PDFs up to 32 MiB with at least two embedded OCR pages to check. It receives the verified PDF over a private pipe. Allow memory for both renderers. If the check fails, retry with `--audit-workers 1`. This setting is independent of `--scan-workers` and `--threads`.

`rip --ocr scan` accepts `--scan-workers 1` or `--scan-workers 2`. This caps concurrent page readers per import, not files or independent imports. On macOS, `auto`, `vision`, `vision-detect` and `vision-fast` default to a cap of 2. `vision-detect` uses automatic language detection on each image. Its cache is separate from the two English readers. Both workers use the chosen mode. Other configurations default to 1 and reject an explicit 2. Desk imports stay serial.

Two workers require at least two pages, reported parallelism of at least four and an actual Apple Vision reader. Otherwise scanning proceeds serially. PDFium renders on one thread. Two independent helpers use the same Vision mode on adjacent pages. Each helper has a 120-second frame deadline and an 8 MiB reply limit. Results stay in page order. If the second helper fails to start, retry with `--scan-workers 1`. The import report gives the actual `reader` and `optical_workers` (0 for no optical reading, 1 for serial, 2 for paired reading).

`studio audit --against` compares original input words. Saved edits stay outside this check. Supply an independent scan of the same PDF. The source digest, page count and each page's coordinate frame must match. See `optical` for totals and `optical.pages` for page counts.

`source_words_compared` counts unique pairs (`exact` + `different`). `comparison_status` is `not_requested` without `--against` (`optical: null`), `no_selected_embedded_words`, `no_unique_optical_pairs`, `compared_pairs_exact` or `compared_pairs_differ`. Exact applies only to compared pairs. Other findings can still require review.

| Count | What it covers |
| --- | --- |
| `live_original` | All non-excluded original words, including unselected neighbors that can prevent a unique match. |
| `selected` | Retained embedded OCR and hidden native words. Each is `exact`, `different`, `ambiguous` or `unlocated`. |
| `optical` | Live OCR words in the scan. `optical_matched` counts reciprocal one-to-one matches (`exact` plus `different`). |
| `optical_unmatched` | No spatial correspondence to a live original. |
| `optical_ambiguous` | A live scan word has competing overlaps, or its geometry or search window prevents a unique reciprocal match. |
| `optical_out_of_scope` | A scan word has a reciprocal one-to-one match to an unselected original. No textual comparison was made for the pair. |
| `original_conflicts`, `optical_conflicts` | Excluded OCR alternates with different text targeting selected originals or matched optical words, respectively. Counts are records, not distinct targets. They do not enter the live word counts. |

`--include-alignment` requires `--against`. It adds nonempty per-page lists. `pairs` gives differing matches as `{original,optical,numeric}`, numeric first. `numeric_differences` includes punctuation changes when either word contains a numeric character. `optical_unmatched_slots`, `optical_ambiguous_slots` and `optical_out_of_scope_slots` identify unpaired scan words. `original_conflict_slots` and `optical_conflict_slots` give `{alternate,target}` in the respective project. Use `studio inspect PROJECT --page N --words` there. Pages start at 1 and word slots at 0 within each page. Keep both projects and reports private.

A page requires review for a different, ambiguous or unlocated selected word, an ambiguous optical word or either kind of conflict. Any unmatched optical word requires review, including on pages with visible native text and no selected words. A selected count of zero means no embedded words were compared on that page. Out-of-scope words alone do not trigger review. For a complete report, exit 2 means `audit.held_pages` is nonempty or at least one page set `optical.requires_review`. Exit 0 means neither condition held. A command error without a report is not a finding.

### Export the reviewed project

Use `raw.librarian` only if its wording is reliable and no contrast hold remains. Export checks contrast even with `--sensitive-copy`. It does not enforce the separate optical comparison. If the layer is stale or held, review and correct `scan.librarian` against the PDF instead. If neither reading is reliable, stop.

Receipt verification checks file integrity. To verify the wording, compare the text with the source page. Keep the separate `--against` report with both revision IDs (`version.revision` and `optical.scan.revision`). Check saved edits against the PDF. Replace `REVISION` with `version.revision` from `studio inspect` on the chosen project. Run only the matching command.

```sh
"$app/librarian" studio export raw.librarian --revision REVISION --output original-edition
"$app/librarian" studio export scan.librarian --revision REVISION --output scan-edition
```

### Optional local cleaning

For likelihood cleaning, use a kit with a verified `librarian-rank`. If the scorer is absent, skip the likelihood example and its retry. See [Alternative model choices](#alternative-model-choices) for other options. The following example assumes you chose the original project. A focused reread is not an independent scan. Before sending material to a separate model host, confirm the destination and approval for that content.

```sh
"$app/librarian" studio clean raw.librarian --output edition \
  --reread focused --reader vision \
  --model-file "$model" --profile likelihood
```

Rank-only requires `--model-file` and supports only `likelihood`, the default. The standard kit also accepts `--ranker "$app/librarian-rank"` for this command and the retry below.

The focused reread checks suspect and missing text in a new `edition.read.librarian` project. `studio clean --reread` accepts only `focused`, `missing` and `all`. To clean a Selective or Structure copy, use it as the input and omit `--reread` and `--reader`. Restricted Studio on this Mac requires the bundled Vision helper for automatic OCR. Use the full CLI if you need an installed Tesseract.

Likelihood scores two fixed readings through local process pipes without generating text. Compare `edition/edition.md` and `review.json` in that folder with the PDF. Check unresolved readings, reused decisions and submitted calls. Keep the assets, `text.md`, `receipt.json` and `changes.patch.json` together. The edition includes proposed changes. Cleaning leaves project edits unapplied.

The JSON `coverage` object counts questions. Manual-only items, prior human decisions and `inspect_source` questions are outside the eligible set. When the language safeguards would withhold either choice, the reader records `unscored` as `both_require_review`. Neither a cache entry nor a model call is needed for that question. Compare both readings against the printed page. The default `studio check-held` scope includes these questions. An eligible question can have a fresh or cached comparison, an abstention, or an invalid response. One question can take more than one model request. A withheld recommendation or keep means both readings remained plausible. Check these against the page even when the model expressed a preference.

Counts of protected blocks and pages pending OCR cover the whole project, including on a page-scoped run. A complete set of comparisons does not certify the rest of the document.

## Check content before transfer

Keep input folders under your control until import finishes. For queued folder imports, Studio rechecks source identity before import. It opens the path separately. The terminal desk exports the project revision you selected. Compare `source_blake3` and `revision` in `receipt.json` with the intended project before transferring an edition.

Inspect `receipt.json` even for text-only exports. It can reveal the source digest, sensitive page numbers and word positions involved in hyphen changes. Check `coverage` against the PDF. The optional survey records the presence of form widgets, signature fields, annotations and redaction marks. Items may be hidden. A signature field can be empty. Studio does not validate PDF signatures or confirm field values. Treat missing survey data in older projects or receipts and pages listed in `unexamined_overlay_pages` or `incomplete_overlay_pages` as unknown.

Review `redaction_word_overlap_pages` and `incomplete_redaction_check_pages`. Studio checks word boxes against available redaction rectangles. It can miss covered text even when neither list contains a page. Excluding a word from the reading copy leaves the original evidence in the project. Inspect the exported text, review files, patches and images for confidential material. Images inside PDF form objects can appear in page crops. A matching receipt does not establish that redaction was effective.

## Alternative model choices

This section applies only to the standard kit. To run local chat voting on the same reread with a verified `llama-server`, use a new destination.

```sh
"$app/librarian" studio clean edition.read.librarian --output chat \
  --model-file "$model" --llama-server "$app/llama-server" --profile scored
```

`scored` requires token log probabilities. With `--model-file` alone, Studio selects likelihood when the sibling ranker is available and otherwise defaults to scored chat. Restricted Studio checks for helpers beside the CLI. Supply the absolute path of an approved executable to select another one.

For an approved OpenAI-compatible service, replace the model-file and executable options with `--endpoint` and `--model`. Use the actual socket and model ID. Each chat completion must be a JSON object with that exact ID or configured alias in `model`. Missing, null or mismatched IDs stop the request. Older pairs lacking confirmation remain available for inspection, but cannot satisfy a cache lookup or batch acceptance. A matching ID does not verify the service’s model weights. Check the approved deployment separately. The local likelihood ranker has no chat endpoint.

```sh
"$app/librarian" studio clean raw.librarian --output service \
  --endpoint unix:///private/var/run/studio.sock --model local-model \
  --service-revision release-1 --profile portable
```

- On a disconnected Mac use a protected absolute Unix socket path without spaces or escapes, or numeric loopback such as `http://127.0.0.1:8080`. Verify who controls the listener. HTTP provides no TLS protection.
- A separate private network installation can use HTTPS to a literal RFC1918 or bracketed IPv6 unique-local address. Use a certificate valid for that IP. `--ca FILE` adds PEM certificates to standard trust roots. TCP accepts an optional `/v1` base. Studio posts to `/v1/chat/completions` without proxies or redirects.
- `portable` is the service default. `structured` requires strict JSON Schema support. Likelihood is local only. `--use-local-token` reads `LIBRARIAN_LOCAL_TOKEN` from the environment. Keep secrets out of commands. Protect the process environment.
- Using a bearer token turns off both reads and writes in the model decision cache. Two accounts can see different models at one address. Even with `--fresh`, Studio saves no decisions to this cache. Existing files stay in place. A local OCR pass keeps its own cache setting. The finished edition and its review still contain the results.
- Services receive document excerpts and may log or forward them. Studio cannot verify retention or the declared model. Change `--service-revision` when weights change under one name. Address restrictions and offline launch options provide no system-wide network isolation.

## Recover an interrupted clean

Keep the original project and any completed reread. Combined reread and cleanup check the original and derived histories and bookmarks before publishing. A change in either can stop publication. Reopen both projects to compare changes. A separate run on the child cannot see newer edits or marks in the parent. If those changes are needed, run a new combined cleanup from the current parent.

After an interruption, use the child directly only if it is the revision you want to continue.

```sh
"$app/librarian" studio inspect edition.read.librarian
"$app/librarian" studio clean edition.read.librarian --output retry \
  --model-file "$model" --profile likelihood
```

If no child was published, repeat the original clean from `raw.librarian` with a new output name. Preserve any unreadable child for investigation.

## Verify a transfer and run a supervised trial

Start with a public PDF on the intended workstation. Use a new project for each comparison. Keep the original read-only and record the source digest, project revision, approved inventory hash, device, OS, renderer, reader and model settings. Keep the transfer record **outside** the kit, project and edition. Keep all of them inside the approved workspace.

### Match the edition to its project

After an attended export, use the project that supplied the final reading. For a combined reread and clean, select the derived `.read.librarian` project. The following example uses the original project and its export. Keep both folders idle.

    project="$base/raw.librarian"
    edition="$base/original-edition"
    "$app/librarian" studio verify "$edition" --project "$project"

Compare `source_blake3` and `revision` with the intended source and edit history. Require `project_checked` to be true. Record the exact `receipt_blake3` in the approved transfer record at publication. On receipt or after moving the files, set `digest` from that separate record and update both paths. Never obtain the expected digest from the arriving copy.

    "$app/librarian" studio verify "$edition" --project "$project" --expected-receipt "$digest"

Require success, `pinned: true` and `project_checked: true`. For a proposal, require `marks_current` to be true before applying changes. For an ordinary export it is null. If only the edition can travel, omit `--project` and record that project verification remains outstanding. Compare any material wording with the source page. The kit inventory uses SHA-256 and the edition receipt uses BLAKE3.

### Record the trial before making a decision

1. Agree on the task, the error limits, who can stop the trial and the last usable version. Group related scans, attachments and revisions by matter. Keep entire matters and document templates aside for a blind check. Count every attempt, including failures.
2. Ask two readers to record critical facts independently before viewing the output. For each fact keep the page, box or row, heading, exact wording, party, date, amount, sign and units as applicable. Reconcile against the original. Mark illegible evidence unresolved.
3. Compare the raw project, the reread and the optional model proposal separately. Check unflagged pages as well as warnings. Include faint text, exhibit IDs, mixed scripts, redactions, signed values and multi-page tables. Confirm that a stopped job leaves a visible incomplete state. Reopen a completed result with the network disconnected.
4. Keep a record for each workflow and source family. Count missing or invented facts, misassigned labels, incorrect signs or units, conflicts, abstentions and errors that drew no warning. Record time to first usable text, time to verify, retries, memory use and the slowest jobs. Separate cold and warm runs.
5. Pause the affected workflow on a consequential silent error. Keep the failure and its version. Return to the previous process, investigate and repeat with a fresh reserved set. Recheck when the software, model, renderer or document template changes.

| Trial record | Enter before sign-off |
| --- | --- |
| Scope and decision | Allowed use, excluded use, reviewer, date, proceed or hold |
| Source and version | Matter code, source family, page, location, source and receipt digests, kit, settings |
| Outcome | Expected and observed value, evidence, warning, reviewer action, unresolved issue |
| Denominators | Matters, documents, pages, critical facts, completed and failed attempts |
| Recovery | Previous verified version, stop reason, next check, person responsible |

Keep the existing workflow in parallel. Require a named reviewer to check each consequential fact on the original before relying on it. No unattended calculation, filing or transfer follows from a successful verification.

## Retain and protect working files

Clean and rereads with `focused`, `missing`, `all` or `--scan-pages` can reuse project caches. `--fresh` skips reuse and saves new results. `--no-cache` disables cache reads and writes. Existing data stays in place. Selective and Structure always run without caches and reject `--fresh` even when planning. Protect `observations`, `decisions`, `.marker-cache` and any older `renders` as document material.

A completed fresh comparison can retire the previous decision even when the model abstains or a required score is missing. For chat, Studio saves up to 16 changed decisions at a time under the project lock. Each update targets only the entry observed before that comparison. A cooperative stop can save completed comparisons. A failed exchange or a forced exit can leave earlier entries in place. Repeat with `--fresh` to recompute them.

Studio renders published source crops from the checked project PDF without a disk cache. It can reuse one rendered page in memory. On `studio export`, `--no-cache` drops that page after each crop. The exported image files remain on disk.

After cancellation or interruption, check for completed projects and cached results before retrying. Temporary output folders sit beside destinations. Standalone chat uses a private mode `0700` folder under `/tmp` for its socket, home and temporary files. Vision and the ranker each get an individual temporary working folder. A crash can leave files behind. Check for running workers before handling leftovers under local retention rules. Studio provides no secure erasure guarantee.

## Install for multiple accounts

The Mac app and standalone Studio package are staged inside a private temporary directory. Published program directories and executables use mode `0755` and data files use `0644`, even when the builder uses a private umask. Install the verified package in a location the intended accounts can read and traverse. Only a trusted administrator should be able to replace the program in a shared installation. Operator-supplied GGUF files, projects and exports remain separate. Set their permissions for the intended users.

## Build the Mac app

On an Apple silicon build Mac with Python 3.11 or later, Xcode command line tools, Rust and preloaded dependencies, supply trusted PDFium and inference directories from the same kit. Use a new output path under a private directory.

```sh
cargo build --locked --offline --release -p librarian-cli --features studio-offline --bin librarian-studio
python3 tools/package_workbench.py --binary target/release/librarian-studio \
  --pdfium "$PDFIUM" --inference "$INFERENCE" --output "$OUT/Librarian Studio.app"
codesign --verify --strict --deep "$OUT/Librarian Studio.app"
(cd "$OUT/Librarian Studio.app/Contents/Resources/Runtime" && shasum -a 256 -c SHA256SUMS)
```

For the standard app, omit `--inference` to ship without bundled GGUF tools. The default ad hoc signature is for local evaluation. Use a trusted signing identity with `--identity` and follow the receiving organization’s distribution and verification procedure before deployment. Transport the full bundle and verify it again at the destination.

### Optional structure models for either kit

Both `tools/package_studio.py` and `tools/package_workbench.py` omit structure assets by default. For standard or rank-only builds, add `--structure-engines PATH` with the unmodified `engines` directory prepared by `librarian engines install --structure` in the full CLI. Use paths without links. Stage and publish outside that directory. Keep `--pdfium` and any required `--inference` argument.

For local text recognition with Paddle OCR, use `--paddle-engines PATH` in either packager. On the preparation machine, run `librarian engines install` in the full CLI and point this option at the resulting `engines` directory. The same path restrictions apply. You may supply both options together. Use the same directory twice when it contains both sets of models.

**Choose the offline readers.** Both `tools/package_studio.py` and `tools/package_workbench.py` accept `--paddle-engines PATH` for base Paddle OCR. Point it at the prepared `engines` directory. To include extra readers, add `--paddle-reader NAME` once per reader. Choices are `quick`, `cyrillic`, `arabic`, `devanagari`, `korean`, `thai`, `tamil`, `telugu` and `greek`. For example, `--paddle-reader quick --paddle-reader thai` adds `rec-quick` and `rec-thai`. Each folder includes `inference.onnx`, `inference.yml` and `manifest.json`. The packager checks each requested pair against the release pins. Restricted Studio compares the optional readers on disk with the list in build.json. Missing or unexpected pairs stop Paddle OCR. Verify the inventory against its separately recorded SHA-256 before running the transferred kit. Extra readers can change a transcription. Check `paddle` in `build.json` and `ocr.paddle.optional_readers` in `studio doctor` against the installation used for qualification. The 512 MiB limit covers the whole runtime.

Both packagers check the manifests, sizes and pinned hashes. They sign one copy of ONNX Runtime 1.22.0 and include its license and notices. The structure option adds four `model.onnx` files. The base Paddle option adds two ONNX models and their matching YAML files. Check `build.json` for each requested group and verify `SHA256SUMS`. Packaging checks `studio doctor` for `structure.installed` or `ocr.paddle.assets_present` as applicable. These checks establish file presence. Exercise each requested engine on a known public sample before trusting the installation.

For a read-only comparison on an existing edition run `librarian studio check-held PROJECT --edition EDITION --reader paddle`. Compare the readings with the source before applying any changes. Omit both engine options to keep the smaller Vision package.

### Rank-only app and terminal kit

Build the rank-only CLI immediately before packaging. Both Cargo builds write the same binary path. Choose a new destination for each package. `tools/package_workbench.py --rank-only` compiles the Swift app with `-D RANK_ONLY`.

```sh
cargo build --locked --offline --release -p librarian-cli --features rank-only --bin librarian-studio
python3 tools/package_workbench.py --rank-only --binary target/release/librarian-studio \
  --pdfium "$PDFIUM" --inference "$INFERENCE" --output "$OUT/Librarian Studio.app"
python3 tools/package_studio.py --rank-only --binary target/release/librarian-studio \
  --pdfium "$PDFIUM" --inference "$INFERENCE" --output "$OUT/Studio"
```

Both rank-only packages require the static arm64 `--inference` build with server and scorer records. The packagers check the CLI mode through `studio doctor`, compare the recorded scorer source hash with `tools/rank.cpp`, require distinct server and scorer hashes and ship only the scorer for GGUF comparisons. They check for consistent ad hoc signatures or a common signing certificate.

Repeat the app signature and inventory checks above. Run the copy and doctor checks for `Studio/` in the terminal kit and `Librarian Studio.app/Contents/Resources/Runtime/` in the app.
