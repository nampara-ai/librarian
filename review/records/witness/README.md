# Financial evidence across page breaks

Research branch codex/ledger-records-20261227. Starting point [6894428](https://github.com/nampara-ai/librarian/commit/6894428a98d287415d721a1454b1f048fd7fc2b2). See the [plan](PLAN.md), [earlier instance work](../instances/) and [current implementation](../../../tools/bench/forensic_witness/).

The experiment asks whether the reader can establish which fiscal year owns an amount when a cash flow statement continues without its column headings. Two reporting entities inside one filing can have exactly the same cash movements. Each can satisfy the other's arithmetic. The work therefore tests identity separately from arithmetic.

This is a CPU research path for native text in annual reports. The trial uses the existing Fast layout and records programs, a Python proposal pass and a separately checked lookup index. Production routing, default parse output and the native binaries remain unchanged. A generalization claim needs further independently scored issuers, especially cases with indistinguishable totals and missing folios. Scanned pages, other languages, wall time and comparative performance against other products remain outside these results.

## The first decisions

The preparers registered physical source pages, answer and label digests before grading each panel. Acquisition and exclusions appear with the linked source protocols. These small samples select particular layouts. Financial years, filing styles and corporate families overlap. Counts refer to printed amounts. Several hundred amounts from one layout give little information about transfer to another layout.

* [Five paired statements](../../../tools/bench/instance_header9/PROTOCOL.md) from four reports. The [starting reader](header-first.json) matched 456 of 493 on the opening pages and zero of 239 on the continuations. The first cash proof reached [490 and 239 respectively](header9.json) after exposure.
* [Five dotted statements](../../../tools/bench/instance_dots9/PROTOCOL.md). Both [first readings](dots-first.json) matched 463 of 482. Wheels Up prints the label above a separate line of dots and amounts. Requiring repeated alignment and the exact printed operating subtotal in every year restored seven rows and 19 amounts [on replay](dots9.json). The [four further issuers](../../../tools/bench/instance_dotrep9/PROTOCOL.md) gave [359 of 359 in both arms](dotrep9.json). The new rule had zero activations on that panel.
* The [first freeze](https://github.com/nampara-ai/librarian/commit/5f44ad74c5c83330ddc2ce731edec09124cd7faf) preceded the [eight-pair replication](../../../tools/bench/instance_headrep9/PROTOCOL.md). Its [first result](headrep9.json) was 19 to 105 of 364 on continuations. All 86 additional matches came from a later NexPoint report sharing two fiscal years with the earlier study. The three familiar families supplied 19 to 105 of 179. Five statements from four new families supplied zero of 185 in each arm. The opening count remained 644 of 816. Further work on financing splits, closing balances and continuing operations gave [338 of 364 and 816 of 816](replay/headrep9.json). Those are exposed results.
* The [second freeze](https://github.com/nampara-ai/librarian/commit/e2fd766c53256233c23514f7e7b09423fbcb93a0) preceded [two additional banks](../../../tools/bench/instance_headlast9/PROTOCOL.md). On [first exposure](headlast9.json) both arms matched 200 of 200 on the openings and zero of 49 on the continuations. A common parent caption supplied the cash account for beginning and ending balances. First Financial also breaks immediately before net movement. After these two changes the [replay](current/headlast9.json) matched 49 of 49. Neither fix has an independent positive replication here.

## What qualifies a claim

[Trial scoring](../../../tools/bench/forensic_witness/trial.py) uses the [existing scorer](../../../tools/bench/forensic_instances/score.py). Credit requires the registered physical label, supported numeric position, matching signed value and correct period. The scorer also counts wrong values, signs, unknown periods and labels, duplicates, evidence reuse, unsupported claims and assertions in missing positions. A held cell receives zero credit. There is no arithmetic fill of missing amounts.

[Cash evidence](../../../tools/bench/forensic_witness/cash.py) starts with adjacent physical pages from one layout and a printed annual header. It rebuilds the table from word positions and checks existing supported rows. Depending on the break, it checks the available split section operands against their subtotal, uses operating, investing and financing totals plus applicable disclosed effects to check movement, and checks opening cash, movement and closing cash. The special closing and movement breaks use the available earlier totals. Each path tests period assignments using decimal identities and carry across consecutive fiscal years. A unique printed order must survive. A missing section operand can leave an individual column without a section subtotal proof. The aggregate records three such lanes across the paired trials. The proof records the actual columns checked. The import path reconstructs the cash proof before returning the index.

The [lookup checks](../../../tools/bench/forensic_witness/custody.py) bind the unit and caption to source text, locate the header above the data, require the account body to support the row and examine neighboring punctuation. An adjacent detached parenthesis can change the sign of a figure. The separate minus check needs cell edges to distinguish that sign from a dash in another period. A failed check leaves the source and the reason available for review.

## Current replay

The [isolated results](current/) and the [complete reports](windows/) agree on every scored counter in these five panels.

| Marked targets | Entering this pass | Current replay | Held within missed |
| --- | ---: | ---: | ---: |
| Paired openings | 1,300 / 1,509 | 1,506 / 1,509 | 3 |
| Headerless continuations | 19 / 652 | 626 / 652 | 2 |
| Dot leaders | 822 / 841 | 841 / 841 | 0 |

Across these panels the current reader had zero recorded sign, numeric, label, period, duplicate, unsupported, reuse or claimed-absent errors. The 29 uncredited targets include 24 supplemental amounts at MVB and five held amounts at Assurant. The MVB continuation lacks a discriminating link to its years. All six three-column assignments remain possible under the available arithmetic. The Assurant holds involve vertical separation between the account body and figures in two filings. The rule preserves the review requirement. Excluding those cases from the denominator would conceal the outstanding work.

## Falsification

The [first substitution run](attacks.json) admitted two hybrids between Apartment Income REIT Corp. and its operating partnership. They share the totals. The harness deliberately bypasses normal file identity and substitutes every other second page. The new reader checks printed page continuity whenever both pages show an isolated final page number. Matching prefixes and consecutive numbers are required in that case. Missing printed numbers leave the physical-page and other evidence checks in force. Identical amounts on entities with absent or misleading folios remain a risk.

The [final challenge](current/challenge.json) accepted 14 original pairs and abstained on one. It rejected 210 of 210 mismatched pairs. Across those 14 accepted originals it also rejected all 70 nonidentity column permutations and 84 altered closing balances. These trials include an increment in the final decimal place and a sign reversal. This is a controlled stress test on exposed pages.

The [separate intervention study](interventions.json) covered 196 document entries and 210 tables on 18 existing panels. All 6,762 explicitly addressed original rows remained accessible, with zero new holds across 41,698 cells. Deliberately altered proposals that passed the earlier checks included 92 changed scales, two borrowed years, four neighboring-row assignments and 145 sign omissions (79 parentheses, 30 prefixes, 36 suffixes). The new checks rejected all 243. The neighbor test selects vulnerable directions deliberately. These counts measure resistance to the listed edits. They cannot estimate naturally occurring error rates.

The [control sweep](controls.json) reproduced all 14 input projection digests over 1,366 archived entries including 200 DP-Bench pages and 507 text and 503 table ParseBench entries. It compares serialized financial proposals using cached layouts. Public benchmark scores and end-to-end throughput were not measured in this study.

## Whole reports

The [original full-file results](whole/) cover the six earlier panels. On their marked pages the full context lost 68 VICI amounts on page 85. The [window reader](../../../tools/bench/forensic_witness/windows.py) tries eligible one-page and adjacent two-page views throughout the document. It retains source and layout identity, original word addresses, limits and header dependencies. It grades only after generating proposals. Overlapping candidates abstain unless a single page agrees exactly with its unique enclosing view on row addresses, labels, cells, units and headings. The [initial pass](windows-initial/) kept both overlapping views out in one dotted statement. The [final pass](windows/) accepted their agreement. These are supplemental views. Existing unselected pages retain their original reader and lookup behavior.

The six earlier panels went from 4,026 to 4,094 exact matches on 4,094 previously marked targets, including all 68 at [VICI](windows/finalfresh.json). Across all eleven panels there were 61 document runs, 9,882 pages and 5,472,972 layout words. PG&E and Apartment Income each contributed a shared PDF under two reporting entities. Deduplicating by publisher SHA-256 gives 59 files and 9,556 pages. There were 47 proposed page occurrences, 30 on that run's selected pages. No marked page lost exact matches. Only registered targets have an accuracy denominator.

A complete filing exposed a missing ID on an appendix candidate before projection. [Annual row closure](../../../tools/bench/forensic_instances/annual_rows.py) now requires a previously confirmed ID before that candidate can support a later heading. The affected file completed on rerun. The earlier instance checker retains the source digest for the historical run. This study checks the revised source against the new receipts. Three duplicate launches for z002, z004 and z005 encountered exclusive-create refusals. Each has a single verified result. No successful and failed trials were pooled.

## Secondary transcription and row completeness

The [secondary check](extra.json) deduplicates the original PDFs and excludes the union of registered pages for each source. It observed nine additional proposed pages, 136 emitted rows and 363 emitted amounts. It compares the account text plus all emitted amount tokens with one unique span of up to three adjacent nonempty Poppler layout lines. It normalizes Unicode compatibility forms, whitespace and dot leaders while preserving signed digits. On the strict comparison 107 rows containing 321 amounts agreed. A further 27 rows containing 40 amounts agreed after reinserting the literal printed long dashes in their physical order, requiring agreement with each emitted column index. That second comparison was added after inspecting mismatches. A transcription match supplies no independent validation of period or entity.

Two rows remained unmatched. On Wheels Up page 90, empty positions have separate dollar signs in addition to the dashes. The reader reports the one printed amount in the third position. On NexPoint page 134, in the earnings-per-share schedule, the Basic row carries three printed figures. The proposed view retained only the first. Both missing figures exist in the native layout. The comparison counts emitted figures, so its denominator cannot measure omissions. The keyed statements above exclude this page. This is a real completeness failure in an optional view.

[Omission checks](../../../tools/bench/forensic_witness/omissions.py) implement an additional lookup guard, tested separately after that observation. They locate distinct annual headings from original words. On a sparse row, the guard inspects the line of the retained amounts. A numeric token outside the owned label, caption and amount evidence can trigger a hold if its center lies within half the smallest header spacing of a missing period. The guard records the column and word location and marks the entire row for review. It preserves all previous review reasons and supplies no new values. It requires an existing row, surviving numeric evidence, a common physical line and distinct printed years. Entirely lost rows, nonannual headings and figures displaced to other lines need separate detection.

The [archived deletion trials](deletions.json) used the same 18 baseline projections as the intervention study. Of 6,762 rows, 3,569 qualified for annual inspection, including 636 with empty positions. The additional check held zero original rows. Each trial independently removed one cell from an annual row with at least two populated cells, leaving the PDF word stream intact. A detection required the removed column and one of its actual source words. The guard localized 9,287 of 9,290 deletions. All three misses involve one dividends row in sample x004 of repeat. One figure sits about 4.8 PDF points away from the other two vertically. The line grouper separated it. This diagnostic counts overlapping artificial edits on exposed rows.

The [view trial](holds.json) reviewed all 47 proposed page occurrences. It held one row across 1,241 rows with 3,037 emitted cells. That was the partial Basic EPS row above. It identified both missing columns. Across the two PDF repetitions the reader produced equal row and table evidence, including word locations, despite distinct layout and projection identifiers. The [private view exporter](../../../tools/bench/forensic_witness/views.py) rechecks full source, baseline and ordered proposal digests. A first attempt to use the publisher hash as a unique view key encountered the two layouts of the same filing. The exporter now keeps entries separate under their registered keys. The omission audit compares financial evidence across repetitions. The optional guard has a successful reproduction on one exposed natural failure. A new positive case is still required.

Some exploratory passes ended with process status 137 during full-file corroboration and view generation. The rerun releases the full layout after each source and checks each regenerated proposal digest. The private export resumed with the remaining uncompleted sources. No raw PDF, layout or row export is committed.
## Reproduction

From a repository checkout run the following public receipt checks. They verify recorded counters, manifest and code bindings, baseline agreement and study scope. They do not reconstruct the private inputs.

```sh
export PYTHONPATH="$PWD/tools/bench"
Z=tools/bench/forensic_witness
python -B tools/bench/forensic_arbiter/check.py
python -B tools/bench/forensic_arbiter/test_probes.py
python -B tools/bench/forensic_instances/check.py
python -B "$Z/check.py"
python -B "$Z/test_omissions.py"
```

For a fresh extraction, follow each panel's protocol and source hashes, for example [header9](../../../tools/bench/instance_header9/PROTOCOL.md). Use the original publisher PDFs in the prepared private directory. Use Python 3.12 with PyMuPDF 1.26.6 and blake3, Poppler pdftotext, and the native parser, PDFium and records fingerprints in [REPEAT.json](../arbitration/REPEAT.json). The native source revision is 1c561fb966a9f331f4e8a2ff8471216d0faa8fa7. The examples use a Linux CPU set of 0 through 3 and two parser workers. Some research jobs overlapped. Use fresh absolute output paths and protect diagnostic streams.

```sh
set -eu
umask 077
taskset -c 0-3 bash "$Z/frozen.sh" "$WORK" "$NEW" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$Z/trial.py" header9 "$WORK" "$NEW"
taskset -c 0-3 bash "$Z/whole.sh" header9 "$WORK" "$WHOLE" "$PARSER" "$PDFIUM"
for p in "$WHOLE"/pdfs/*.pdf
do
    python -B "$Z/context.py" "$WHOLE" "$(basename "$p" .pdf)" "$RECORDS"
done
python -B "$Z/windows.py" header9 "$WORK" "$WHOLE" "$OUTPUT"
python -B "$Z/challenge.py" --pair "$WORK" "$NEW" --pair "$REP_WORK" "$REP_NEW" --pair "$LAST_WORK" "$LAST_NEW"
```

The final command uses the three paired runs in header9, headrep9 and headlast9 order. To check extra pages supply extra.py with one --panel STUDY WHOLE OUTPUT triple per panel in alphabetical order, using every study in windows/. For archived runs, attacks.py and controls.py each take the layouts directory, source PDF directory and previous result directory. [Acquisition records](../../../tools/bench/instance_headlast9/acquisition.json) include failed fetches. Publisher availability may change. Original PDFs, extracted text, keyed row values, diagnostics and binaries remain outside this repository.

The next test should freeze this reader before retrieving a new set of annual reports. Include unrelated issuers with common parent cash labels, page breaks at movement and at the closing balance, supplemental-only pages, and pairs from multiple entities in filings without folios. Record first decisions separately for new families and new years. Require evidence of correct activation on new families before enabling automatic release in the product.

For the deletion study run omissions.py with the same three directories as attacks.py for each panel. For the view test create a new private directory with views.py followed by its destination and one --panel STUDY WHOLE pair for each of the eleven panels. Then pass that directory as the single argument to omissions.py. The final checks require the complete set of regenerated active views. Treat the private directory as a working copy under the same access controls as the underlying filings.
