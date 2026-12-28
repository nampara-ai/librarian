# What survived a fresh document test?

Kepler · 27 December 2026. This is a small paired pilot on Linux. Keep the early reconstruction work. Keep the original page geometry available when adding structure. Require new evidence for incremental improvements to the financial candidate.

[Original papers and table checks](papers/) · [Reproduction guide](RUN.md) · [Batch receipts](results/receipts.json)

## Evidence by change

We held the native page evidence fixed and changed the layout implementation, using 24a91c8 immediately before e706772. The latter bundled eight decision trees with changes to table discovery, segmentation and reconstruction. These are differences for the entire bundle. Each source gets one vote in the macro average. Row totals show the actual number of assertions recovered.

| Target | Before | After | Correct gained / lost | Sources won / tied / lost | Macro gain, percentage points | Paired 95% interval |
|---|---:|---:|---:|---:|---:|---:|
| Financial issuer, two amounts under their periods | 10/84 | 60/84 | 51 / 1 | 5 / 2 / 1 | +59.0 | +22.5 to +86.5 |
| Court and public fees, label and amount in separate cells | 36/93 | 62/93 | 26 / 0 | 3 / 5 / 0 | +26.6 | +1.6 to +62.5 |
| Government and statistics, two amounts under their periods | 63/96 | 65/96 | 13 / 11 | 2 / 5 / 1 | +3.9 | -28.2 to +38.8 |
| Scientific diagnostics, selected values across ordered cells | 25/47 | 40/47 | 15 / 0 | 2 / 0 / 0 | +32.3 | Two papers |

The finance gain survived across five issuers. The fees include repeated prices. Restricting to 44 rows with unique prices within a block gives 23 to 35. In Canada the newer parser preserved the amounts and detached their fiscal headings, losing eleven previously correct links. The UK gained twelve rows and Hong Kong gained one. Removing the prior BLS publisher gives 63 to 65 on 81 rows. Chance, shared templates and selection can dominate these small samples.

The same scored memberships held at 240a0e8 and 894abf5 in the fixed-input replay. The two archived production-style executables, 005f9d4 and 894abf5, had zero gains and zero losses on those primary targets in the full documents. Markdown changed in two of 74 files, both in the official cohort. Adjacent unscored structure changed. Neither an invisible gain nor harm outside these checks can be ruled out. Keep narrow regression claims for the historical benchmark. A ratio between a historical table composite and these different row outcomes would have no defined interpretation.

## Cost and routing

With 894abf5 on isolated target pages, Selective plus structure scored 93/96 official rows, 79/84 financial rows, 52/93 fees and 43/47 scientific probes. Relative to Selective alone that gained 28 and lost zero official rows, gained 21 and lost two financial rows, lost ten fees and gained five scientific probes. The single image-only financial report had ten legible expense rows. Selective alone recovered ten label and number sequences, with zero successful period checks across those rows. Do not assume a flat transcript establishes a fiscal period.

Keep both outputs when the structure pass changes an existing association. Verify the column above the value and require printed source positions. Send conflicts, multiple plausible paths and detached periods to review. Validate an automatic choice on a fresh publisher sample. Choosing the highest scoring output per document using these answers would leak the labels.

The receipts include one-worker wall times, process peak resident memory in KiB as reported by wait4, counts and engine mode. Model-enabled jobs exceeded 1 GiB. Compilers and other work contended for the same host. Timing differences here do not establish speed or operational cost on a Mac. No external inference or billed API calls.

## Same numbers under different typography

The generated controls cover 12 layout variants of one synthetic schema, with four related contents each. The independent layout scorer found every signed amount in its printed position. It recovered 1,328/1,776 full associations. The follow-up records CLI scorer recovered 1,628/1,776 on each archived build. It preserved all 480 negatives and all 144 blank locations. All 148 missing complete associations belonged to one layout under all four content variants. All four affected files carried review flags. Sixteen fully correct files also carried flags. A policy routing every flagged file would review 20/48 files. See [projection tests](paired/RECORDS.md). No production risk rate follows from this generated test.

## Comparing PDF tools

These results describe the specific extraction modes used. A person can read a rendered page, combine columns and infer labels from a diagram. That ability needs a separate test.

| Documents | Poppler layout line | Librarian Fast line | PyMuPDF default table cells | Librarian Fast table cells |
|---|---:|---:|---:|---:|
| Fees | 88/93 | 73/93 | 28/93 | 62/93 |
| Official | 86/96 | 76/96 | 47/96 | 79/96 |
| Financial | 70/84 | 71/84 | 0/84 | 71/84 |
| Scientific | 27/47 | 27/47 | 7/47 | 40/47 |

The table cell columns above measure the row and ordered amounts. Adding the period test gives 47/96 and 0/84 for the default PyMuPDF finder on official and financial rows respectively. Fast got 65/96 and 60/84. Hand transcription used Poppler to locate many public rows, favoring pages it could read. Markdown can emit HTML, and the line check follows the first label occurrence even when it is in preceding prose. A miss can mean a wrap, a combined cell or a detached header. These are assertion counts, not character error rates.

For scientific A the fixed grid score was 13/15 in Fast and with structure. For B it was 27/32 in Fast and 30/32 with structure. B has a captioned chart whose final two horizontal tick labels reverse in the extracted text. On A a chart and institutional metadata interrupt a two-column sentence. Preserve a rendered region with captions and the associated original coordinates for verification. Independent visual review remains necessary for graphical relationships.

## Scope

The assessor selected 24 full public PDFs, one per publisher, with 261 labeled rows and 453 amounts, plus two scientific papers with 47 selected rows. The generated pilot adds 48 one-page documents. Count related samples together. One real financial report is image-only. Sampling was purposeful. Selection notes, failure logs where available, source hashes, and rehydration scripts are in the cohort folders. The Japan data are credited to JAPAN NATIONAL TOURISM ORGANIZATION (JNTO). The US employment release is distinct from the older BLS cost index example. A numeric URL tail matched decimal digits in an unrelated validation statistic. We found no exact public PDF, SHA-256 or full URL overlap in the audited trees. This check cannot detect every shared template, training source or prior private run.

The fee and financial cohorts had separate annotation from the implementation. The same evaluator prepared both. A second assessor froze government rows. The synthetic generator and scorer were fixed before running the models. Scientific references were written locally from visual inspection before examining the corresponding outputs. The protocol preceded scoring. The general scorer was implemented during collection. Additional CLI, sign, uniqueness and publisher checks are secondary. All studied sources are now development data.

The metric checks an intact label in one cell and distinct ordered numeric cells on the same emitted row. For public period checks each selected value also requires the specified period text somewhere above its column in that table, including spanning headings. It does not validate every dimension of a record or guarantee unique ancestry. Currency, scale, item identity and source position receive separate explicit checks in the generated records test. The scientific scorer accepts an average with its parenthesized retention rate in one cell. Unselected fields, excess rows, complete-table precision and review minutes on real work remain unmeasured. Failed and missing target pages count as misses. The paired bootstrap uses 10,000 draws of source IDs with replacement, seed 71247061. One source per publisher makes publisher and document effects inseparable.

[Reproduction](RUN.md) · [Protocol](PLAN.md) · [Aggregate JSON](results/pilot.json)

## Post-freeze investigation

The branch starts at 9c409af, the tip of PR 129. During the trial main merged that PR at a95de6b. Both have Git tree 63db9dee3aa5d6fa92b0252bcc60229ab88d35ff. The branch includes that merge. We compared the pinned source and change a7f59a7 (local d61e94e) on 74 full documents (721 pages), including the two contributed papers. The executable pairs count repeated inputs separately in results/receipts.json. All 54 batches finished with 505 file attempts for 505 inputs including repeated runs, slices, raster controls and glyph tests. Replaying 24a91c8 and e706772 over full-document positioned inputs reproduced the primary row changes observed in the isolated-page replay. The same Selective plus structure and Standard plus structure primary memberships held on all 30 target pages. The two structure modes were tested on 894abf5.

The source of one major scientific error is PDFium's per-position Unicode API. It exposed adjacent high and low surrogate values for the same painted glyph. The old loop rejected each half. The candidate checks for an exact valid pair at consecutive indices with the same positive ink bounds, font and render mode, excluding generated positions. Both indices are consumed together. Ambiguous inputs keep existing fallback handling.

* On paper B, replacement characters dropped from 1,300 to two. The emitted Markdown contains all 649 supplementary characters with the same counts as Poppler. Their order differs. On page five the two remaining marks describe two parts of a vertical mathematical delimiter. Both have raw code 13. They still need visual evidence.
* The printed batch variable returns to the throughput headings. The three newly successful frozen probes are rows distinguished by mathematical parameters in bit-width labels. The candidate achieved 43/47 on the frozen grid check, up from 40/47. That is an in-sample diagnostic.
* A later audit found a transcription error in one numeric reference and three collisions with repeated labels in other tables. With the corrected cell the candidate gets 44/47. Restricting the lookup to the manually identified printed table as well gives 47/47, with the unpatched build at 43/47 under the same rules. This assisted result depends on knowledge of the correct table. It cannot certify autonomous table selection or complete mathematical fidelity.
* Markdown was byte-identical on paper A, all 24 public documents and all 48 synthetic ledgers. This includes 1,082 unresolved replacement marks on a financial report that remain a separate problem. The glyph test generated three additional PDFs with 80 supplementary characters apiece across three fonts. The baseline recovered zero of 240. The candidate recovered all 240 in sequence. The two focused Rust tests passed, including exhaustive valid scalar round trips. The full workspace test suite and cross-platform builds have not run here.

### Negative controls and scan risk

The secondary assessor reversed unequal period values and flipped each sign separately on 178 eligible public rows. It matched zero of those corrupted alternatives on each of five tested configurations. This tests scorer sensitivity to those particular errors. It cannot count all bad records or capture all failure modes of the parser.

For the six image-only derivatives from two sources per cohort, Selective and Selective with structure recovered 0/25 and 0/25 separate fee rows, 13/24 and 22/24 official period pairs, and 12/17 and 15/17 scientific checks. The fee Markdown retained fifteen label-amount sequences in each mode. These are clean grayscale rasters at 160 dpi. Check noisy originals independently.

### Next acceptance decision

Keep the reconstruction bundle with a detached-period check. Keep the glyph correction isolated for native integration testing. Test the financial heuristics again with independent publishing systems and the exported records as the primary outcome. Run a fresh evaluation after any change to the routing rules. Preserve the original page, region and header coordinates at handoff. A consumer should be able to verify each proposed value in its printed context.

## Follow-up after branch review

The [Unicode regression](unicode_gate.py) exercises three more fonts, adjacent and repeated symbols, and independent numeric row anchors. In the [original build](results/gate-9c409af.json) none of the 180 supplementary symbols survived. The [candidate](results/gate-fixed.json) preserved all 180 in sequence in both native words and Markdown. All 36 numeric anchors and glyph groups stayed on the correct physical rows. The test also verifies that six deliberately malformed code units still require review. It uses a separate seed and three fonts absent from the initial glyph control.

At the time of the review, the Studio second-reading branch at 37bee72 and financial records at 42f45c2 each merged cleanly in Git's in-memory merge simulation. The three other parser lines at 50445e7, ac17a93 and 170a368 conflicted on exactly the same paths against both a95de6b and this branch. This is a source-level integration check. Rerun the glyph and source-position checks when incorporating any font recovery or table adjudication work.
