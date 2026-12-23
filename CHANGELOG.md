# Changelog

## Rust terminal program 0.1.0 - in development

The Rust program and its graphical interfaces are on `main`. Version 0.1.0 remains in development.
The entries below this section describe the legacy Python/Swift application. This section is not
named "Unreleased" because the release workflow of the legacy application refuses a tag while
entries stand under that name, and these entries belong to a different program.

- Command-line and terminal interface in Rust, with a shared core that also builds to WebAssembly.
- `parse`: local PDF parsing into Markdown and a typed JSON layout model, with no model calls.
  With `--ocr`, scanned pages are read by a local OCR engine.
- `rip` and `studio` create editable PDF projects. Inspect word geometry, figures, tables and reading
  order in the terminal or the Mac workbench. Preserve the PDF, compare independent OCR with
  embedded text and export Markdown with source references and optional illustrations.
- The restricted Studio build supports local OCR and optional local model review. The editor
  can apply or reject proposed changes. The original extraction remains available.
- `clean`: a queue with checkpoints, budgets and full-text search, and three pipelines. The fast
  pipeline reads a PDF with the parser, cuts the text into sections at its headings, and has the
  model repair each section with edit commands that the program carries out on numbered lines;
  check rounds show the model its changes word by word until it confirms the section. The editorial pipeline reads page
  images. The archival pipeline is kept so that older jobs can resume.
- `changes`: the editing record of a job cleaned by the fast pipeline: rounds, commands and words changed.
- Fast pipeline: the editor replaces one request per passage and the refusal of replies by word
  counts. New settings `processing.section_words`, `processing.edit_rounds` and
  `provider.temperature` (0 for Cerebras and Groq). New prompts `edit`, `check`, `survey` and
  `brief`; the prompt `fast` is gone. A rate-limited request waits for the provider's reset
  without using up an attempt.
- Terminal interface: a key kept for one session is asked for again after a restart without a
  billed request; the Save screen says when no system credential store can be used; the engines
  are installed only for the documents that need them, and a missing OCR engine no longer stops
  a queue of PDFs of the fast pipeline.
- ONNX Runtime 1.22.0 is taken from Microsoft's NuGet package, because the release archives first pinned are no longer published.
- Reasoning tokens that an endpoint reports only in its total are counted against the budget.
- Read a prepared edition in the Mac app, a paired local browser or a private
  Cursive Portal. Each uses the same Rust service as the CLI. In the Mac app,
  configure provider profiles, discover models and check the connection.
  The paired page cannot administer credentials or install processing engines.
- The reader and `passage --cell` distinguish a verified position, a combined
  entry and an unavailable position. Add `--find` for possible text matches.
  The reader no longer picks the first equal value as the original. Check the
  transcription against the source even at a verified position, especially after OCR.
- The reader and source inspector apply the same numeric boundaries. Searching
  for `17` can find `17%` without marking part of `217`. Full-text search still
  returns candidates that need checking against the original.
- The PDF layout inspector reuses a verified page index. A change to the saved
  layout invalidates reuse. The initial inspection still reads the layout.
- The PDF parser can distinguish aligned tables with the same column names
  but different units, such as kilograms and pounds. Word extraction preserves
  text in cells that continue a merge and distinguishes footnotes from endnotes
  with the same number.
- **See cell** now brings a verified PDF or image cell into view in the edition. A
  distant choice loads the target rows, keeping the header and previously drawn rows.
  Closing **Source** by mouse or keyboard returns focus to the marked cell. The
  arrow keys reach the adjacent Markdown row across a gap. The passage JSON
  includes an optional zero-based `display` address. The reader clears the previous
  mark if the next cell has no verified, visible position.
- The setup wizard supports system credential storage.
- Native command-line packages for Apple Silicon macOS, Intel macOS, Windows x64
  and Linux x64. A private Mac candidate can bundle the engines under a separate
  application identifier. See [installation and recovery](docs/RUST_FOUNDATION.md#install-upgrade-and-recover)
  before using an existing library.
- The source checkout's PDF comparison tools preserve earlier outputs and stop
  on an incomplete parse. The benchmark can run a local OpenDataLoader JAR and
  score saved Markdown with the same evaluator. The run report includes the
  applicable document counts and input and output fingerprints.

See `docs/RUST_FOUNDATION.md` and `docs/PARSING_FOUNDATION.md`.

## 1.10.3 - 2026-11-06

Keep small models' output instead of rejecting it over lost page markers, and stop serving
stale extractions after a failure.

- Restore page-break markers a model drops or invents. Small models (gpt-oss-120b on a real
  57-page book) left out two to four of a chunk's ten `<!-- page-break -->` markers on every
  attempt, so 40% of the book was published as unedited source. Each source break is now put
  back by aligning the words on either side of it (`page-breaks-restored`); only a break that
  cannot be placed still rejects the chunk.
- Read figures, tables, and equations with AI vision. With "Read figures, tables and equations
  with AI vision" on (`LIBRARIAN_FIGURE_VISION_ENABLED=true` and a vision-capable model), PDF
  pages that carry raster images, vector charts or ruled tables, typeset mathematics, or no text
  layer are rendered with PDFium and sent to the model, which returns Markdown with `**Figure:**`
  descriptions (chart values as tables), real Markdown tables, and LaTeX equations in `$$` blocks.
  The reply replaces the page only when it retains the PDF's own words; otherwise its figure,
  table, and equation blocks are appended to the text layer. A scanned page takes the vision
  transcription instead of Tesseract. Reported as `page_vision` in the extraction report. This
  no longer needs the liteparse engine. `LIBRARIAN_FIGURE_VISION_BASE_URL` and
  `LIBRARIAN_FIGURE_VISION_API_KEY_ENV` let the vision model live on a different endpoint from
  the cleaning model.
- Wait out rate limits instead of failing the run: an HTTP 429 now honours Retry-After (or backs
  off up to a minute) for up to `LIBRARIAN_LLM_RATE_LIMIT_WAIT_SECONDS` (default 15 minutes) per
  request without spending the transient-retry budget.
- Keep going when a reasoning model's reply is cut off at the output token limit. gpt-oss-120b
  spends its hidden reasoning from the same budget as its answer, so a whole-chunk reply could
  end with "LLM response was truncated" and fail the document outright. The request is now
  repeated with a doubled budget (up to 65,536 tokens, remembered for later chunks); a reply
  still truncated at the ceiling is a rejected attempt that ends as marked source for review,
  never a failed run.
- Never cache or reuse an extraction with unreadable pages. A PDF whose OCR failed was cached by
  content hash and served again on every retry and reinstall, so a repaired OCR tool changed
  nothing until the library database was deleted. Such extractions are now retried on the next
  run, and the extraction cache version is bumped so earlier results are rebuilt.

## 1.10.2 - 2026-11-06

Fix OCR of scanned pages in the Mac app and tidy printed page numbers.

- Fix built-in OCR failing on every image page in the Mac app with "No such file or directory:
  tesseract_output.tsv". Tesseract was asked for its outputs by config name (`txt`, `tsv`), which
  needs files under the tessdata `configs` directory that the bundle did not ship, so it silently
  skipped the TSV. Outputs are now requested with explicit parameters, a missing output is reported
  with Tesseract's own error, the bundle ships the configs, and the Mac build check exercises the
  real page-OCR function.
- Remove printed page numbers (folios) that recur at the top or bottom of pages from the extracted
  text, so cleaned documents no longer open every page with a stray numeral. The count is recorded
  as `page_numerals_removed` in the extraction report.

## 1.10.1 - 2026-11-06

Complete PDF extraction, content-loss guards that no reviewer can clear, and resumable, explicit long-document cleaning for small and unreliable models. (1.10.0 was tagged but not published: its release run stopped at the dependency vulnerability gate.)

- Refresh locked dependencies with fixes for published advisories in certifi (compromised root
  CAs), Pillow (image decoding and encoding memory-safety issues), urllib3 (HTTPS proxy TLS
  override and chunk-parser denial of service), filelock, msgpack, and the OpenTelemetry
  packages; the macOS bundle and Docker image use these exact locked versions.
- Read PDF text layers with PDFium by default (`LIBRARIAN_PDF_ENGINE=auto|pdfium`): every word
  of the file's own text, OCR only for pages without a usable text layer. The liteparse layout
  engine (which dropped most of a clean page's prose on a real document) runs only when selected,
  or as an opt-in layout enhancer, and always behind a retention guard that measures each page
  against the text layer, replaces failing pages, and falls back to the built-in extractor when
  most pages fail. `extraction_retention` and the engine used appear in the quality report and
  the Mac quality view; the Mac settings expose the engine choice.
- Never lose a document to one unreadable page: a failed OCR page keeps its text layer or an
  explicit marker and is flagged (`LIBRARIAN_OCR_FAIL_ON_PAGE_ERROR` now defaults to `false`),
  OCR never replaces a longer text layer, and a rejected LLM OCR correction keeps the raw OCR text.
- Make content loss a deterministic, unclearable cleaning guard: filler-aware content-word
  retention replaces the 200-word floor, a new `model-elided-text` check rejects ellipses the
  source never had, reviewers can no longer clear either, and cached output is re-checked under
  the current rules. The quality report records `words_retained` per chunk and document.

- Retain reviewer-approved filler reductions when restoring unit checkpoints. Continue
  enforcing numeric/structural guards and explicitly log invalidated checkpoint approvals.

- Check later editorial-risk cues in bounded confirmation batches; never mark partial
  cue coverage as complete. Report excessive review work explicitly and upgrade old receipts.

- Bound adjacent repair merges by the configured unit size. Split oversized unresolved
  legacy checkpoint windows back into source units without reopening accepted neighbors.

- Retry failed chunk fidelity checks with source-grounded repair instructions and a bounded
  budget. Publish exhausted content as explicitly marked source passages requiring review,
  with a strict failure option. Resume accepted units from separate partial checkpoints;
  never store partial passages as clean cache entries. Reprocess legacy raw-fallback caches.
- Keep words, fenced code, and Markdown tables intact at chunk boundaries. Preserve source
  quotations, code indentation, hard line breaks, and intentional repetition during cleanup.
- Report individual cleaning attempts and fidelity failures in live progress. Persist rejected
  candidates and failure diagnostics for review without logging document text.

- Show unresolved source passages, repair reasons, and locations in the Mac quality report.

- Separate advisory semantic review from blocking structural validation. Advisory findings
  and unavailable reviewer responses are reported without driving content rewrites; strict
  review remains opt-in, and unchanged prose skips advisory review.

- Freeze accepted source-aligned units across retries, preserve their exact bytes,
  checkpoint them before chunk completion, and apply a separate per-unit retry budget.
  Log accepted unit IDs and hashes; retain neighboring context without reopening approvals.
- Add experimental source-aligned prose editing with protected numeric data, source-order
  patches, source-reading support, and neighboring source and edited context. Keep the
  released cleaning-prompt default unchanged.
- Add an editorial evaluation CLI, frozen test corpora, independent assessments, and retained
  development-failure summaries. Evaluation references are withheld from editing calls.
- Improve provider compatibility and failure handling, including reasoning/token dialects,
  bounded JSON recovery, access/credit failures, response limits, and cancellation of sibling work.

- Keep numeric reading evidence consistent across transport units. Recognized missing-zero
  decade spelling uses the available source paragraph rather than an arbitrary character
  radius; quantities, versions, durations, quoted labels, and paragraph boundaries remain guarded.

- Persist each review approval immediately with serialized checkpoint writes. Preserve
  audited filler removal across retries, validate frozen bytes before rendering, exclude
  accepted units from repair-window merges, and retain merged units’ unspent retry budgets.
- Update output availability in the publication transaction, so late publication failures
  cannot advertise an unavailable file.

- Keep quoted continuations provisional until their preceding boundary settles;
  explicitly defer premature legacy approvals rather than trapping a repair against
  an immutable neighboring quote. Confirmation explanations cannot replace the proposal
  they approved. Preserve every individual approval in the persisted audit trail.
- Continue without malformed or truncated optional spelling/source-reading aids, with
  diagnostic warnings; use existing metadata fallback for truncated classification.
  Access and transport failures remain terminal and resumable.

- Use the same source-aware comma joins for review and final assembly, preventing
  an original word gap from appearing before a generated leading comma.
- Require bounded, explicit editorial-risk decisions in strict prose review. Preserve
  genuine alternatives, uncertainty, quotations, and examples; retain audit receipts
  and upgrade only legacy units missing the new review facet.

## 1.9.0 - 2026-09-20

PDF fidelity, reliable long-running processing, and an actionable final quality review.

- Improve extraction of complex and scanned PDFs: normalize damaged table-of-contents layouts,
  remove repeated page furniture, retain source-grounded titles and numeric facts, recover content
  from figure-heavy pages, and preserve figures with portable exports.
- Make processing more resilient to provider throttling and slow jobs. Retry transient model failures,
  keep partial progress, refresh stale extraction when reprocessing, and continue tracking backend
  jobs that outlast the app's initial wait.
- Add source-grounded quality reports and a final refinement pass that addresses reported document
  issues before export. Guard refinements against invented or omitted numbers and ignore PDF margin
  numerals that are not document content.
- Make review items actionable in the Mac app, and export only completed runs so unfinished output
  is not mistaken for a finished document.
- Refresh locked dependencies with fixes for recent advisories in anyio, httpcore2, httpx2, and
  soupsieve; the macOS bundle and Docker image use these exact locked versions.

## 1.8.4 - 2026-09-12

The first signed and notarized macOS app, plus the LLM provider fix for current OpenAI models.

- **The macOS app is now signed with a Developer ID and notarized**, so it opens with no
  Gatekeeper warning and no `xattr` workaround. Getting there fixed a real defect in the build:
  the post-signing smoke test ran the bundled interpreter inside the freshly sealed bundle, and
  Python wrote hundreds of `__pycache__` files into it, silently invalidating the code-signature
  resource seal — harmless for ad-hoc builds, but Apple's notary rejects such a bundle as
  "Invalid". The build now runs every in-bundle check with `PYTHONDONTWRITEBYTECODE`, prunes
  bytecode caches immediately before sealing, and strictly re-verifies the seal after the smoke
  test so any future post-signing mutation fails CI with a clear message. The app also sets
  `PYTHONDONTWRITEBYTECODE` for the backend it launches, so a notarized bundle is not modified
  on first run. A rejected notarization now prints Apple's per-file reasons in the CI log.
- Fix every LLM request failing against current OpenAI models — `Unsupported parameter:
  'max_tokens'` (GPT-5.x, GPT-6, o-series) and `Unsupported value: 'temperature'` (reasoning
  models) — which surfaced in the Mac app as "Couldn't process this file" on every chunk. The
  OpenAI-compatible provider now negotiates the request dialect per model: it starts with the
  classic `max_tokens`/`temperature` form (still the only form Ollama, LM Studio, DeepSeek and older
  gateways accept), switches to `max_completion_tokens` and/or drops `temperature` when the server
  rejects them, and remembers the result so a run of many chunks pays at most one extra round-trip
  per parameter rather than one per chunk. Applies to every provider preset (Anthropic, OpenAI,
  DeepSeek, Ollama, LM Studio, Custom), all of which route through this provider.

## 1.8.3 - 2026-08-23

Dependency security patch plus a figure-vision fix.

- Fix figure-vision enrichment silently doing nothing with liteparse 2.2.x. liteparse emits image
  placeholders as `![](img_p1_1.png)` at runtime, but Librarian only looked for the older
  `![](image_...)` form (liteparse's own type docstring still shows the old form), so no placeholder
  ever matched and no figure was described even with `LIBRARIAN_FIGURE_VISION_ENABLED=true`.
  Enrichment now matches either form, so a future placeholder-format shift can't disable it again.
- Ship the pinned dependency security updates that missed the 1.8.2 cut. 1.8.2 was tagged before
  these bumps merged, so its bundled runtime (macOS app + Docker image) still pinned the vulnerable
  versions. 1.8.3 releases from current `main`, so the fixes are in the bundle:
  - **pillow 12.2.0 → 12.3.0** — resolves 12 advisories (PYSEC-2026-2253/2254/2255/2256,
    3451–3454, 3493–3496).
  - **cryptography 48.0.1 → 50.0.0** — resolves 3 advisories (PYSEC-2026-3552/3553/3554).
- `pip install`/source users on 1.8.2 already resolved the fixed versions via the `>=` ranges; this
  release matters most for the pinned macOS app and Docker bundles.
- **The native macOS app is now Apple Silicon only; the Intel (x86_64) DMG is discontinued.**
  cryptography (pulled in by `markitdown[pdf]` via pdfminer-six) dropped Intel macOS wheels at
  49.0.0 — the same release that fixed the advisories above — so a self-contained, security-patched
  Intel app can no longer be built from prebuilt wheels. Intel Mac users should install with
  `pip install "nampara-librarian[all]"` or run the Docker image; both stay patched.

## 1.8.2 - 2026-07-20

macOS app fix — **no engine or Python changes**.

- Fix "Engine didn't start" on the 1.8.0/1.8.1 macOS app. The 1.8.0 signing change enabled the
  hardened runtime for ad-hoc (unsigned) builds — which is what CI ships when no Developer ID
  certificate is configured — but only attached the `disable-library-validation` entitlement to
  Developer ID builds. The hardened runtime then enforced library validation with nothing to
  satisfy it, so the bundled Python could not load its third-party native extensions (pydantic-core,
  Pillow, PDFium, …) and the backend crashed on startup. Ad-hoc builds no longer enable the
  hardened runtime (restoring the 1.7.1 behavior), so the embedded interpreter loads its extensions
  normally; Developer ID builds keep the hardened runtime plus the entitlement for notarization.
- Add a post-signing smoke test to the macOS build: it runs the signed interpreter through the
  app's real startup import chain (`librarian` → `pydantic` → `pydantic_core`), so a signing
  regression that blocks native extensions fails CI instead of shipping. The previous OCR and
  connectivity checks ran only against the unsigned bundle and could not catch this.

## 1.8.1 - 2026-07-09

Re-release of 1.8.0 with a dependency security patch — **no application code changes**.

- Security: bump `soupsieve` 2.8.3 → 2.8.4 (a transitive dependency via BeautifulSoup, which
  MarkItDown uses) to resolve two high-severity advisories, CVE-2026-49476 and CVE-2026-49477.
  Librarian only exercises soupsieve when parsing HTML through the optional MarkItDown extractor;
  the bump ships in the pinned runtime bundled with the macOS app and Docker image.
- Packaging: 1.8.0's code and Docker image published correctly, but its GitHub release was created
  outside the release workflow, so the workflow could not attach the build artifacts (the Python
  wheel/sdist and both macOS DMGs) to the immutable release. 1.8.1 re-runs the release cleanly so
  those downloads are available.

If you already run 1.8.0 (via `pip`, the Docker image, or source), the only change to pick up here
is the soupsieve security patch. Mac users who could not download a 1.8.0 DMG should install the
1.8.1 DMG. See the 1.8.0 notes below for what actually changed in the feature set — most visibly,
plain-text documents now get real Markdown headings for their titles and chapter/section lines
(`cmos_v4`).

## 1.8.0 - 2026-07-08

Quality release: the full codebase-audit fix wave (#50) plus plain-text heading inference.

- Plain-text documents now come out with real structure: the new default cleaning prompt
  (`cmos_v4`) renders conventions-only structure as Markdown headings — a leading title/byline
  becomes `#`, standalone chapter/section lines ("Chapter 3", "Introduction", "Part Two") become
  `##` (joined with their title line when it follows), and a title block repeated before every
  chapter collapses to its first occurrence. Tightly scoped: nothing is promoted unless the source
  visually sets it apart, and documents that already carry Markdown headings are left alone.
  `cmos_v1`–`cmos_v3` remain bundled, so existing run provenance and cleaning caches stay valid.
- Cleaning fidelity (from the audit): chunk seams no longer duplicate text (chunks tile exactly,
  with read-only predecessor context for continuity), truncated LLM responses are detected and
  raised instead of silently published, blank cleaning results are never cached or published, and
  the prompt now demands verbatim numbers, dates, units, identifiers, and tables.
- Extraction accuracy: DOCX in true document order, EXIF orientation applied before OCR,
  transparent images no longer OCR as black pages, multi-frame TIFFs keep all pages, image→PDF
  conversion honors embedded DPI, and long documents are classified from a head+middle+tail sample
  instead of the first 8,000 characters.
- Search: full-text indexes rebuilt with Porter stemming — "dividend" now matches "dividends".
  Existing text re-indexes automatically on first startup after upgrade.
- Reliability: extraction cache now applies to `import` (re-imports of identical content are
  near-instant), reprocessing after a chunking change no longer fails, migrations apply
  transactionally, interrupted runs are reconciled at startup, canceled runs stop their sibling
  cleaning workers, SSE progress streams no longer drop the final events, and the engine exits
  cleanly if the desktop app that launched it dies.
- Performance: indexes for the hot query paths, one tesseract pass per page instead of two,
  batched cache reads, vectorized deskew, and `admin db-maintain --prune-cache-days N` to reclaim
  cache space.
- Security: secret redaction covers URL-embedded credentials, bearer tokens, and common provider
  key formats; `X-Forwarded-For` handling is spoof-resistant; the supply chain pins the bundled
  Python runtime and Homebrew installer to verified digests.
- Agent/CLI surface: `--json` everywhere it was missing (`import`, `convert-dir`, `admin runs`,
  `admin queue`, `admin run-cancel`, `admin run-retry`, `version`), a new `admin config` command
  prints the redacted effective configuration, and `/config` exposes the full (secret-free)
  settings surface.
- macOS app: Add Files from the toolbar/⌘O, Stop actually cancels the engine run, a new Library
  window (⌘L) with search / save-a-copy / delete, failure Details popovers, slow first launches no
  longer misreported as failures, figure-vision and cleaning-style settings, and Reclaim Disk
  Space + an effective-configuration panel in Diagnostics.

## 1.7.1 - 2026-06-26

- Standalone images (PNG/JPG/scans) now get the full liteparse pipeline — reconstructed tables,
  headings, and figures — instead of flat OCR text. liteparse needs a PDF to do this and normally
  shells out to ImageMagick to convert an image; Librarian does the conversion with Pillow (already
  bundled) and orients the image upright first, so images extract at the same fidelity as PDFs with
  no ImageMagick dependency. The built-in OCR path remains the per-image fallback.
- Sideways and upside-down images and scans now extract real text instead of garbage: before OCR,
  Librarian auto-rotates pages upright using Tesseract's orientation detection (`osd.traineddata`),
  applying the rotation only when detection is confident so a correctly-oriented page is never
  flipped. On by default for both standalone images and scanned PDF pages; disable with
  `LIBRARIAN_OCR_AUTO_ORIENT=false`. Best-effort and graceful — if orientation can't be determined
  (e.g. too little text, OSD data unavailable), the page is left as-is.

## 1.7.0 - 2026-06-26

- The macOS app now ships the high-fidelity liteparse engine as its default (the bundled backend
  already installs the `[all]` extras), with fully offline OCR: the app points liteparse's bundled
  Tesseract at the same bundled `eng`/`osd` traineddata via the new
  `LIBRARIAN_LITEPARSE_TESSDATA_PATH` setting, so scanned PDFs are read without any first-use
  language-data download. `librarian doctor` now reports liteparse availability.

- Vision-LLM figure/chart enrichment (opt-in, `LIBRARIAN_FIGURE_VISION_ENABLED`). With the liteparse
  engine active, each embedded figure image is sent to a vision-capable model that returns a
  description and, for charts, a reconstructed Markdown data table; the result is injected next to the
  figure's placeholder so otherwise-lost chart data becomes searchable, classifiable text. Bounded by
  `LIBRARIAN_FIGURE_VISION_MAX_FIGURES`/`_MIN_BYTES`/`_MAX_BYTES`/`_MAX_CONCURRENCY`; uses
  `LIBRARIAN_FIGURE_VISION_MODEL` (defaults to the cleaning model). Per-figure failures are swallowed
  so one bad image never fails the document, and the output-affecting vision settings (model, figure
  cap, and the size/length gates) fold into the extraction-cache signature so toggling them
  re-extracts instead of serving stale text. Providers gained a `describe_image` capability (OpenAI-compatible vision content parts;
  deterministic mock for tests/dry runs).
- High-fidelity PDF/image extraction via the optional `liteparse` engine
  ([liteparse](https://github.com/run-llama/liteparse), Apache-2.0). When the `liteparse` extra is
  installed (included in `[all]`), PDFs and images are extracted to Markdown with reconstructed
  **tables, headings, lists, and figure placeholders**, OCR-ing only the pages that need it, and
  bundling its own PDFium + Tesseract (no `poppler` system binary needed for PDFs). The richer
  Markdown feeds the existing cleaning/classification/OKF pipeline unchanged. `LIBRARIAN_PDF_ENGINE`
  selects `auto` (default; liteparse when installed, otherwise the built-in pdfplumber + Tesseract
  path), `liteparse`, or `legacy`; the built-in path remains a per-document fallback. See `NOTICE`
  for attribution.
- Content-hash extraction cache: extracted Markdown is cached by source SHA-256 plus a signature of
  the extraction configuration (engine + OCR options), so re-ingesting unchanged files — or the same
  bytes across documents — skips the parser/OCR work. The cache is config-aware (changing the engine
  or OCR settings re-extracts rather than serving stale text) and never caches failures (transient
  errors retry). New migration `0009_extraction_cache.sql`; toggle with
  `LIBRARIAN_EXTRACTION_CACHE_ENABLED` (default on). `admin db-stats` reports the `extraction_cache`
  row count.
- Extraction timeout ceiling: `LIBRARIAN_EXTRACTION_TIMEOUT_SECONDS` (default `0`, disabled) bounds a
  single document's extraction so one pathological file cannot hang a batch, raising
  `ExtractionTimeoutError` when exceeded.
- Directory imports now convert/ingest files with bounded concurrency
  (`LIBRARIAN_IMPORT_CONCURRENCY`, default `2`), so the per-file extraction work overlaps instead of
  running strictly one at a time. Output paths are reserved up front to stay collision-free, and
  result order, manifest resume, and per-file failure isolation are preserved. Set it to `1` for
  fully sequential imports; raising it speeds bulk imports but, for `--process`/`--queue` runs, also
  multiplies with `llm_max_concurrency`, so keep it modest on rate-limited providers.

- Classification now captures a recurring-publication identity so editions of the same report are
  connected over time: `issuer`, `series_title`, a normalized `series_key`, and an orderable
  `period`. The new `dewey_v5` prompt extracts issuer/series/period; the `series_key` is derived
  deterministically by stripping date/period tokens so monthly editions converge, and falls back to
  a distinctive source filename when the model gives no series (generic names like `report.pdf` are
  ignored). Documents classified before v5 keep parsing with these fields unset.
- OKF export surfaces the series: each concept lists its other editions under a `## Series Editions`
  heading ordered by reporting period, and carries `issuer` / `series` / `series_key` / `period` as
  frontmatter extension fields. `librarian export-okf --series <key-or-name-fragment>` (and the
  `series` query parameter on `GET /export/okf`) filters a bundle to one series.
- New migration `0008_classification_series.sql` adds the four nullable columns and an index on
  `series_key`.

## 1.6.1 - 2026-06-14

Relicensed to MIT, plus an OKF output mode in the Mac app and a small PDF cleanup. (The v1.6.0
tag was accidentally created on the v1.5.0 commit before this work merged; protected tags cannot
be moved, so it is retained as inert history and superseded by 1.6.1.)

- **License changed from Apache-2.0 to the MIT License.** Librarian is now fully permissively
  open source; see [LICENSE](LICENSE).
- The Mac app gains a **"Markdown (OKF bundle)"** output format. Selecting it makes the
  destination folder an Open Knowledge Format bundle: each finished document is folded into a
  Dewey-organized tree of concept files (with a debounced whole-bundle rebuild so indexes and
  cross-links stay consistent), instead of writing one file per document. The other formats
  (Markdown / Plain Text / JSON) are unchanged. Built on the OKF producer shipped in 1.5.0.
- PDF page section markers are now level-four headings (`#### Page N`) instead of `## Page N`, so
  page boundaries no longer dominate a document's heading outline.

## 1.5.0 - 2026-06-14

Librarian can now emit a processed corpus as an Open Knowledge Format (OKF) v0.1 bundle — a
vendor-neutral, agent- and human-readable knowledge format
([spec](https://github.com/GoogleCloudPlatform/knowledge-catalog/tree/main/okf)). Turn a pile of
scanned PDFs, transcripts, and documents into a portable knowledge wiki an agent can reason over.

- New `librarian export-okf ./bundle` (and `GET /export/okf`, `GET /documents/{id}/okf`) render
  processed documents as conformant OKF concept files: markdown with YAML frontmatter, organized
  into a Dewey-derived directory hierarchy, cross-linked to same-classification siblings, and
  accompanied by generated `index.md` files for progressive disclosure. The bundle root declares
  `okf_version: "0.1"`. Filters: `--classification-prefix`, `--tag`, `--limit`; `--json` summary;
  non-zero exit when nothing matches.
- The classification stage now also produces a one-sentence `description` (the new `dewey_v4`
  prompt), used as the OKF concept abstract; documents classified before v4 fall back to the first
  sentence of their synopsis. Frontmatter maps title → `title`, the one-line abstract →
  `description`, tags → `tags`, the document kind → `type`, with the Dewey code/label and
  confidence as extension fields. There is no runtime OKF dependency — Librarian emits the format
  directly. See [docs/OKF.md](docs/OKF.md).
- A Mac-app "Markdown (OKF bundle)" output format is a planned fast follow.

## 1.4.0 - 2026-06-13

Makes the CLI fully scriptable, so an agent can drive bulk document processing end to end
without scraping human-readable tables.

- `--json` now covers the core query and control commands: `ingest` and `process` return the
  new `document_id`/`run_id` (plus run status and chunk counts), `status` returns
  `status`/`stage`/`total_chunks`/`completed_chunks`/`failed_chunks` and the event list for
  polling, and `list`, `show`, and `search` (with or without `--details`) return structured
  records — `show` and detailed `search` include the Dewey code, title, tags, and summary.
  Output is clean, unstyled JSON suitable for piping into `jq` or a parser.
- Combined with the existing `import --recursive --process --report report.json` (full JSON
  report), `import --manifest <path> --resume` (idempotent bulk imports across restarts),
  non-zero exit on any failed item, and SHA-based ingest de-duplication, the CLI is now a
  complete machine-driveable surface. The README documents the automation flow.

## 1.3.0 - 2026-06-13

Scanned and image-based PDFs now work in the Mac app, out of the box.

- The Mac app bundles the OCR toolchain (Tesseract and Poppler, with English
  language data) inside `Librarian.app`, fully self-contained and relocated so it
  depends on nothing outside the bundle. Previously a PDF with image pages failed
  at upload: macOS GUI apps inherit only a bare system `PATH`, so the engine could
  not find an OCR binary even when one was installed via Homebrew. The app now puts
  its bundled OCR tools (then common Homebrew locations) on the engine's `PATH` and
  sets `TESSDATA_PREFIX`.
- A single unreadable page no longer sinks a large mixed PDF: failed pages are
  skipped and recorded in the page manifest, and ingest fails only when no text can
  be extracted at all. Genuinely unreadable PDFs now get a clear "this may be a scan
  with no readable text" message instead of a generic failure.
- Fixed the misleading "The engine was restarting — press Retry" error on large
  PDFs. OCR ingest can take minutes, but the app's network client gave up after 30
  seconds and mislabeled the timeout as an engine restart. The upload/ingest timeout
  is now generous enough to let OCR finish, so the real result (success or a specific
  error) reaches you.
- The macOS build now compiles each DMG on a native-architecture runner (Apple
  Silicon and Intel) and verifies, on every pull request, that the bundled OCR stack
  reads a generated test PDF end to end — so an OCR packaging mistake fails the build,
  never an immutable release tag.

## 1.2.0 - 2026-06-12

Cleaned documents now come out of the pipeline shelf-ready: named, summarized, and tagged.

- Output files get a clean library filename: the Dewey code followed by an AI-generated
  document title, e.g. `636.1 Saddle Fit and Groundwork Notes.md`. The engine suggests the
  name on every export (sanitized for the filesystem and HTTP headers), the Mac app uses it
  when auto-saving to the destination folder, and identical or near-identical documents that
  produce the same name fall into the existing " (2)", " (3)" collision numbering — never
  overwritten. When classification produced no title, the original filename is used as before.
- Markdown exports open with an 80-100 word synopsis of the document, followed by the
  classification and topical tags, then a separator and the untouched cleaned text. JSON
  exports carry the new `title`, `summary`, `tags`, and `suggested_stem` fields; plain-text
  exports remain the cleaned text verbatim.
- All of this comes from the classification stage, not the cleaning stage: the new dewey_v3
  classification prompt asks for a title and 3-7 tags alongside the existing summary, code,
  and category. The cleaning prompts are untouched, the classifier's response stays
  schema-validated with the existing heuristic fallback (worst case: original filename, no
  synopsis — never a stalled run or altered content), and dewey_v1/v2 remain selectable via
  `LIBRARIAN_CLASSIFICATION_PROMPT_VERSION`.

## 1.1.8 - 2026-06-11

Closes the last silent black hole. A stale preference combination — built-in engine disabled
plus an empty external server address — could survive reinstalls indefinitely; the app started
no engine, sent every file to an empty address, and showed nothing wrong.

- Self-healing: external mode with no usable server address is unreachable by construction, so
  the app now falls back to the built-in engine automatically when that state is detected.
- The Settings toggle can no longer create the state: turning the built-in engine off with an
  empty server address pre-fills the default address.
- No more silence: whenever the engine target is unreachable for any reason, the footer shows a
  red "Engine not connected" pill with a direct Settings link. Healthy stays silent; dead never
  is again.
- The cleaning progress bar now tracks real progress. The engine previously recorded chunk
  completion only after the entire cleaning stage finished, so the bar sat near zero for the
  whole run; it now persists progress as each chunk is cleaned (cache hits credited
  immediately), and the bar fills smoothly across all coherence modes.

## 1.1.7 - 2026-06-11

Fixes "Couldn't reach the AI provider" failures on Macs where the app could connect but the
embedded engine could not. The app's own networking follows macOS system settings; the bundled
Python runtime does not. The app now bridges both into the engine's environment at launch:

- macOS system proxy settings (from `scutil --proxy`) are passed as proxy environment
  variables, so VPN and proxy setups work for cleaning calls, with loopback excluded.
- The macOS system trust store (system roots plus admin-added certificates) is exported to a
  PEM bundle and passed via `SSL_CERT_FILE`, so corporate or security-tool TLS interception
  roots that the Mac trusts are also trusted by the engine.
- TLS-specific failures now say so ("Secure connection to the AI provider failed — a VPN,
  proxy, or security tool may be interfering") instead of the generic connection message.
- The app build workflow now verifies, on every pull request, that the bundled runtime can
  complete a TLS connection to a provider endpoint from the packaged app.
- Files dropped (or retried) while the engine restarts after a settings change no longer fail:
  the app now waits up to 15 seconds for the engine to come back before sending, and
  engine-restart hiccups are labeled "The engine was restarting — press Retry" instead of being
  misattributed to the AI provider.
- Fixed the routing bug behind those failures: in embedded mode, the app could silently fall
  back to the external server address while the engine was starting or restarting, pointing
  uploads at a dead port where retries could never succeed. Embedded mode now always targets
  the embedded engine.

## 1.1.6 - 2026-06-11

Settings becomes connect-first and idiot-proof:

- Pick a provider (Anthropic, OpenAI, DeepSeek, Ollama, LM Studio, or Custom), paste an API
  key — or a server address for local models — and press Connect. The app calls the provider's
  live model listing and answers within seconds: a green Connected line plus a model dropdown
  populated with that provider's actual models (an Anthropic key lists Haiku/Sonnet/Opus;
  Ollama lists the models you have pulled). Picking a model applies immediately and pins that
  model to every cleaning call: "Cleaning with {model}". A bad key gets a clear red failure.
- Demo mode is no longer a choice. Until a provider is connected, Settings shows "Add an API
  key or a local model to start AI cleaning," and the main window's empty state offers a
  "Set up AI cleaning…" link that opens Settings directly.
- Fixed the broken scrolling in Settings: the pane is now a flat fixed-width layout with a
  single non-nested Advanced section, so there is no internal scroll region to glitch.
- Keys stay in the macOS Keychain; DeepSeek keys are now bridged to the engine alongside
  Anthropic and OpenAI ones.

## 1.1.5 - 2026-06-11

The Mac app is redesigned around its real job — a pipeline, not a database browser. One
window, one column, one verb: drop files, pick a destination, let it cook.

- The main window is a queue. Each dropped file moves through Waiting → Sending → Converting
  → Cleaning → Classifying → Saved, and the cleaned file is exported automatically to the
  destination folder the moment processing finishes — zero clicks between drop and
  files-in-folder. Done rows get Show in Finder; failures get a plain-words reason and Retry.
- A destination strip (Save to + Format) sits above the queue, so "where will these land" is
  answered before the first drop. Name collisions append " (2)" — never overwrite, never ask.
- The settings drawer is one pane: provider (Anthropic / OpenAI / OpenAI-compatible / Ollama /
  None), model, and API key, with inline key validation against the provider. API keys now
  live in the macOS Keychain (legacy keys in `.env` are migrated automatically) and are handed
  to the engine through its environment, never written to disk.
- File and transcript tools moved to a menu-bar Tools menu; Diagnostics moved to the Help
  menu (backed by the new `librarian doctor --json`). Engine health appears in the footer
  only when something is wrong.
- Items that stop making progress fail with "Took too long" instead of spinning forever; the
  queue is session-scoped, so relaunches start clean while the engine's own storage persists.
- Lifecycle hardening: backend log handle closed on stop/restart, crashed engines detected
  via terminationHandler, view layer reduced by ~40%.
- Fixed Swift actor-isolation errors that broke the first compile of the app's CLI-tool and
  configuration helpers (`BackendController`'s static path helpers are now `nonisolated`). The
  Mac App workflow now builds the app on every pull request that touches `apps/macos`, so a
  compile failure can never first surface on an immutable release tag again. The v1.1.4 tag was
  burned by exactly that failure and joins v1.1.0–v1.1.2 as inert history.

## 1.1.3 - 2026-06-11

First fully published release of the 1.1 line, containing all 1.1.0 and 1.1.1 changes below.
This repository publishes immutable releases, so assets cannot be attached after publication;
the release workflow now waits for the Mac app DMG builds, collects them as workflow artifacts,
and includes them — checksummed alongside the engine artifacts — in a single atomic release
creation. The v1.1.1 release published with engine artifacts only (its DMG attach step was
rejected by release immutability) and is superseded by this version. The v1.1.0–v1.1.2 tags
remain as inert history: v1.1.2 was accidentally created on the 1.1.1 commit before this
release's pipeline fix merged, and protected tags cannot be moved.

## 1.1.1 - 2026-06-11

Patch release on top of the unpublished 1.1.0. The Docker image build now upgrades base-layer
packages, picking up Debian's fix for CVE-2026-45447 (OpenSSL), which was published mid-release
and blocked the image scan gate. The v1.1.0 GitHub release was never published: its tag hit a
release-assembly race (fixed in this version's workflows) and is retained as an inert tag.
v1.1.1 is the first release with attached Mac app DMGs; all 1.1.0 changes below are included.

## 1.1.0 - 2026-06-11

Librarian 1.1.0 introduces the native macOS app: a self-contained download with the entire engine inside. Release builds bundle a relocatable Python runtime plus the Librarian wheel in `Librarian.app`, launch the backend automatically on a loopback port secured by a random per-launch API key, and store data in `~/Library/Application Support/Librarian`. The app offers drag-and-drop ingest, live per-run progress with expandable run events, cleaned-output viewing with classification, full-text search, Markdown export, and a backend readiness checklist — all over the same public HTTP API the CLI uses. DMG installers for Apple Silicon and Intel are built by the new `macapp.yml` workflow and attached to releases, with optional Developer ID signing and notarization via repository secrets, plus a download landing page under `site/`.

Engine and tooling changes:

- The Mac app's embedded backend requires a random per-launch API key, passed through
  `LIBRARIAN_API_KEY` to the spawned process and attached by the app's API client, so other
  local processes cannot read or modify the corpus over localhost.
- Fixed `database_path` so it defaults to `librarian.sqlite` inside `data_dir`. Setting only
  `LIBRARIAN_DATA_DIR` no longer leaves the SQLite database at a working-directory-relative
  `.librarian/librarian.sqlite` while uploads follow the configured data directory. Explicit
  `LIBRARIAN_DATABASE_PATH` values are unchanged.
- Added a `workspace` conversion output mode and made it the default for `librarian import` and
  `POST /imports`: converted files now land under `<data_dir>/converted` instead of a
  `librarian-converted/` directory created next to the source documents. `convert-dir` keeps its
  explicit `subdirectory` default but also accepts `workspace`.
- Added a `python -m librarian` module entry point.
- Moved the maintainer eval, corpus-eval, benchmark, and synthetic-corpus harnesses to
  `librarian.maintainer`, which ships with source checkouts and is excluded from release wheels.
  `librarian maintainer` commands print an actionable message when the harness is absent.
- Made optional-dependency tests skip cleanly on minimal installs, and made packaging/changelog
  hygiene tests skip outside a git checkout instead of failing.
- Added `httpx2` to the dev dependencies: starlette 1.2 deprecates its httpx 1.x test-client shim
  and leaves it untyped, which broke pyright on fresh installs. The lockfile now pins
  starlette 1.2.1/fastapi 0.136.3 so local runs match fresh CI resolution.
- Enabled ruff's blind-except rule (`BLE001`) for `src/`: every `except Exception` must either
  re-raise or carry an inline justification stating where the error is recorded. The 11
  deliberate boundary handlers are annotated; new silent swallows fail lint. A settings audit
  confirmed all 71 configuration fields are read by runtime code.
- Made the dependency-review workflow guard test version-agnostic so Dependabot action bumps do
  not break CI.
- Corrected `CONTRIBUTING.md` release status and `librarian maintainer` command examples, and
  trimmed the README Docker section to a pointer into docs/DEPLOYMENT.md.

## 1.0.0 - 2026-05-22

Librarian 1.0.0 is the stable release of the local-first document ingestion, cleaning, classification, and search engine. It ships a focused user CLI and FastAPI service for converting documents, importing corpora, running provenance-rich LLM cleaning, classifying outputs with Dewey-style labels, searching SQLite FTS indexes, and exporting cleaned content with optional transcript citation evidence. The release supports Markdown, text-like files, DOCX, PDFs, OCR images, and SRT/VTT transcript normalization, including page-aware PDF extraction with durable OCR page manifests for long-running jobs. Operational commands are grouped under `librarian admin`, while evaluation and benchmark tools are grouped under `librarian maintainer` so the production surface stays clear. The release workflow keeps secret scanning, dependency audit, SBOM generation, checksums, artifact attestations, wheel smoke installation, Docker build, and image scanning, while removing alpha-era mock evidence artifacts from published releases.
