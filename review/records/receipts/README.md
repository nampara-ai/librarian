# FB-02. When an expense becomes a year

Financial records research, 28 December 2026. Starting commit [020e02e](https://github.com/nampara-ai/librarian/commit/020e02e21074eea367b10736b6187856561a561b). [Plan](PLAN.md) · [Reader](../../../tools/bench/forensic_receipts/pipeline.py) · [Offline verifier](../../../tools/bench/forensic_receipts/check.py)

The most serious failure in the project lead's exhibits was an apparently unique answer. When one occurrence of an account disappeared from a proposed table, lookup returned the matching account in another business. The value matched print exactly. The caller had never selected that business.

The new reader keeps the location of a disputed occurrence available while a value is under review. An unqualified request for an affected account now requires an address. In a controlled deletion study, 37 edits produced misleading unique answers. The final check stopped all 37 and preserved all 37 explicitly addressed surviving answers. Detection of arbitrary deletions remains incomplete.

This is an experimental Python reader over native Fast layouts and the existing records arbitration path. The protected entry points are `pipeline.select` and `pipeline.lookup`. A separate caption experiment is in `caption.select`. The application, Rust renderer, shipping binaries and release policy are unchanged. Root owns integration and release. All results below concern the pinned versions in these studies. Packaged application behavior, latency under load, scans, non-English forms and the latest peer-branch native code remain untested here.

## Reproducing the lead's exhibits

The original scripts reproduced their assertions at 020e02e. The supplied 33 synthetic PDFs cover 57 pages. The native path uses the pinned parser, PDFium and records executable followed by the research arbitration and ledger steps. The direct path reads PDF words using PyMuPDF and applies the relevant Python stages. The same exhibits appear on both paths. Count each exhibit once.

### Conflicting evidence on the next page

On [the starting reader](identity-before.json), six of nine invalid continuations and five of six valid continuations released the 15 amounts on page two on each path. One page expressly printed 2024, 2023 and 2022. Earlier cash movement arithmetic still reconciled under 2025, 2024 and 2023. A reconstructed continuation discarded its local caption and inherited the previous years.

[Binding](../../../tools/bench/forensic_witness/binding.py) reconstructs both printed heading blocks, compares years in column order and checks dates, denomination, currency, issuer and intervening scope. It preserves the local word identifiers. A new caption or division requires support. A year-shaped amount can participate in the validated cash bridge, including plain 1230, 1110 and 1000. [Cash reconstruction](../../../tools/bench/forensic_witness/cash.py) checks the evidence again at index construction.

[Final results](identity-after.json) on each path are six valid joins accepted, zero invalid joins accepted and 18 damaged continuation records rejected. This measures the 15 decisions and deliberately modified metadata. It provides limited evidence about entity aliases, unusual fiscal calendars and multilingual captions.

### The 1900 receipt

On North Works, changing the final interest expense from 1899 to 1900 led the incoming reader to treat the three expense amounts as years. Four rows inherited the wrong dates. The [account census](../../../tools/bench/forensic_receipts/census.py) tests continuity through an apparent heading, including neighboring column positions and independent evidence from another schedule. A disputed reading without adequate support goes to review. Printed section titles and compact repeated headings have dedicated controls.

The [component test](census_trial.json) recorded 36 wrong-year values on each input path. [Full selection and lookup](composed.json) reduced that count to zero on each path. Both returned 486 correct amounts out of 504. Twelve legitimate amounts on the lone schedule remain held. Three amounts on that schedule and three in the footnote-marker case are missing. The paired controls also include 14 deliberate row deletions per path. All 14 affected bare requests were refused and all explicit survivors were available.

[The wider deletion study](gap.json) removed one proposal row at a time on six prior panels, retaining the actual publisher layout. Among 1,403 interior deletions across 37 inputs the first check localized 845. It prevented 26 of the 37 newly unique answers. The 11 escapes crossed intervening lines. A [second pass over unclaimed source words](../../../tools/bench/forensic_receipts/residual.py) localized 1,114 and prevented the remaining 11. The 289 unlocalized edits bound the conclusion. These are repeated interventions on known material, with a correction developed on the escapes. The test isolates account lookup. Neither figure estimates a natural error rate.

### Scale, dates and signs

[The ownership study](ownership_trial.json) tests a proposed transfer of genuine words from an adjacent schedule. In the clean stacked example all 30 values remained available. Each reader withheld the affected 21 on the borrowed-unit variant and nine on the borrowed-year variant. An independently printed mixed-scale case withheld 21 and retained nine. [Tests](../../../tools/bench/forensic_receipts/test_ownership.py) include parallel schedules, shared headings, footnotes and the loss of a donor table. A shared heading followed by another sequence of year-shaped amounts can still cause conservative holds.

[Ownership](../../../tools/bench/forensic_receipts/ownership.py) follows consecutive sign and currency tokens in the same amount lane. All nine proposed sign cases on each path gave the expected decision, including omitted minus and dollar tokens, a joined token and the adjacent empty-column dash. The one-row sign fixtures naturally produced zero tables. This result tests supplied proposals against actual word layouts. Automatic extraction of those single rows remains open.

## New publisher panels

The published [first](../../../tools/bench/instance_receipts10/PROTOCOL.md), [confirmation](../../../tools/bench/instance_receiptconfirm/PROTOCOL.md) and [last](../../../tools/bench/instance_receiptlast/PROTOCOL.md) protocols describe acquisition, queries, exact-overlap screens and independent key preparation. Source URLs and digests are in each directory's inputs.json. These annual reports were available in earlier dot-leader screening archives. They supplied previously ungraded issuer families selected for specific printed structures. Companies, subsidiaries, rows and recurring formats are correlated. The preparation uses render equivalence, PyMuPDF and Poppler, which share the PDF text layer. The reference files stay outside Git.

A signed match requires the physical account, column, period, unheld value and sign. A scoped match adds the issuer in the title and the unit in its metadata, each supported by context words. Missing metadata loses credit. Lookup can return a signed number with incomplete scope. Applications requiring fully attributed monetary values must enforce those additional checks before use.

| First decision | Families | Incoming signed | Checked signed | Checked with issuer and scale |
| --- | ---: | ---: | ---: | ---: |
| [Dow, Urban Edge, Valley](first.json) · [lookup](lookup.json) | 3 | 615/615 | 615/615 | 197/615 |
| [Columbia, Benchmark, MPT](confirmation.json) · [lookup](lookup-confirm.json) | 3 | 467/479 | 465/479 | 465/479 |
| [Dominion, Sila](last.json) · [lookup](lookup-last.json) | 2 | 334/334 | 334/334 | 97/334 |
| Sum of successive first decisions | 8 | 1,416/1,428 | 1,414/1,428 | 759/1,428 |

These rows use successive freezes. They measure the first decision on each new panel. Corrections developed after each exposure carry forward to later panels. The combined row does not estimate one fixed reader's performance.

The first [freeze](https://github.com/nampara-ai/librarian/commit/0f3a74b92995b68ba07efa313be4265a621a3ca8) preserved every target and left 418 without attached units. Units in the body of a heading were outside the caption search. [Denomination recovery](../../../tools/bench/forensic_receipts/denomination.py) uses a native unit line associated with the printed annual grid. The first [replay](lookup-replay.json) attached all 615. The paired Dow entities have the same opening and closing balances and net changes, with different subtotals. All six movement identities require a printed exchange-rate adjustment. Urban Edge's partnership distribution equals two owner distributions in each year. The Valley continuation repeats its heading.

The [second freeze](https://github.com/nampara-ai/librarian/commit/f81b149d3b06fa75e63a6dbe54dd2b8d3927db48) and [new registration](https://github.com/nampara-ai/librarian/commit/41b1a5a5d1620db22c3a83878808cbc8fd1553aa) exposed 14 uncredited amounts across the two MPT statements. Both had a partial net income row. A hold on the surviving amount in each explains the initial two-cell decline. The other gaps included a wrapped interest disclosure with dollar figures in its label and an amount between dashes. [The repair](../../../tools/bench/forensic_receipts/held.py) requires complete currency-marked annual slots, intact withheld groups and consistent source ownership. It reprojects and verifies the table while checking that unrelated rows remain intact. [Replay](lookup-repair.json) yielded 479/479. A further 24 amounts outside the fixed answer rectangles remain excluded from that score. [Separate reconciliation](extra.json) matched the eight printed cash composition lines, checked 12 sums and refused eight ambiguous bare queries.

The [third freeze](https://github.com/nampara-ai/librarian/commit/2e46a4172a1c9be0570633e83291b06055a1ca66) and [new registration](https://github.com/nampara-ai/librarian/commit/d99001d51e6dff6df2c9ca8d46bd8046a1dc84f3) preserved all 334 signed targets including 111 detached negative closers. The incoming index already had all 334. Two isolated millions lines left 237 unscoped. The [revised reader](https://github.com/nampara-ai/librarian/commit/5e45358496c119b6cc69cb4c7eae1c6a22f7b480) accepted a single native scale located inside the printed heading above the first numeric row.

[Current replay](current) scored 1,428/1,428 with issuer, period, sign and scale on 520 marked rows, 13 pages and eight families. The targets include 664 negatives. All 132 dash positions remained unvalued. Nine present-side label probes succeeded and nine counterpart requests for absent labels were refused. These paired queries use separate page indices. The absence test measures withholding, without an inference about the economic meaning of an absent account. The replay includes exposed repairs.

[Full-report replay](whole.json) rechecked the first 615 targets inside three unabridged filings totaling 698 pages. All 221 addressed queries matched with issuer and scale. Each source is counted once. The score covers six marked pages within the three reports. The other two panels used extracted full pages. No claim of document-wide completeness follows.

## A title loss inside arbitration

The [two-family follow-up](../../../tools/bench/instance_receiptscale/PROTOCOL.md) measured one account per issuer. The [first run](scale-transfer.json) returned six exact signed values and three with verified physical issuer and scale. Freeport succeeded. Riley failed the additional checks. [A read-only trace](diagnose.json) found a proposal with the correct issuer and nine context words. The compatibility assignment in [election.choose](../../../tools/bench/forensic_arbiter/election.py#L377) copied an empty prior caption over this proposal. Freeport retained its seven context words. Both retained the unit in the underlying column evidence.

An [isolated selector](../../../tools/bench/forensic_receipts/caption.py) accepts a two-line issuer and cash-flow statement heading on a single-sheet, single-table input with empty previous metadata. It requires native, centered, adjacent lines and shared annual and scale evidence. [The exposed replay](caption-replay.json) recovered the three Riley values with their context. It remains separate from the main research reader.

The [four-family registration](../../../tools/bench/instance_receiptguard/PROTOCOL.md) covers PennyMac, TE Connectivity, Bank of Marin and Huntington Ingalls. Each contributes one first-account query. [At first exposure](guard-transfer.json) the incoming arm returned 10/12 signed and 0/12 physically scoped. The regular checked reader returned 12/12 signed and physically scoped, including both PennyMac amounts it recovered. The [caption variant](guard-check.json) preserved all four. All four had usable titles. This tests preservation. A second natural occurrence of an empty prior title remains outstanding.

The [isolated selector was frozen](https://github.com/nampara-ai/librarian/commit/b178899f7ff8c240aa1a1867df30bcc1593687c6) before this follow-up. A later import-spacing correction removed one blank line. Both experiments and the [caption audit](caption-audit.json) repeated with identical decisions. Across 75 inputs comprising 3,360 indexed rows from the scale trial, main panels and archives, the sole change was Riley's metadata. Fourteen proof-level edits to the Riley example blocked recovery. A substituted corporate name with retained structure passed the positive control. The check assesses the supplied print. Source authenticity and legal entity resolution require independent evidence.

## Regression accounting

[Eleven panels](final-archive) preserved 7,067/7,096 signed matches from the previous study. The six older panels account for 4,094/4,094, annual heading panels for 2,132/2,161 and dot leaders for 841/841. The [prior investigation](../witness/README.md) describes 24 unsupported assignments at MVB and five held amounts at Assurant. All remain uncredited. The [preceding run](archive) and final archive have identical incoming projections, per-page counts and outcomes. The one changed output digest in parallel/e0 comes from the printed Loews denomination on the second sheet. Native words 16 and 17 read “(In millions)”. The incoming arm on these eleven panels scored 6,167. Previous versions already achieved the current 7,067 on those panels.

Four [older projection files](historical) came from an earlier stage of the original study. In particular, that stage yielded 808/1,033 on fresh in both arms. I retained those diagnostics. The matched regression uses the revised projection fingerprints from [the intervention record](../witness/interventions.json) for fresh, replication, pages and parallel. Reusing the raw older directories would change the inputs beneath the comparison.

## Reproduction

From repository root, Python's standard library suffices for the new receipt verifier. It checks stored counts, registration hashes, source identities, script versions, reader policy and links between aggregate reports and index digests. Reproducing measurements requires the actual source inputs.

```sh
set -eu
B=tools/bench
F=$B/forensic_receipts
Z=$B/forensic_witness
python -B "$F/check.py"
python -B "$B/forensic_arbiter/check.py"
python -B "$B/forensic_arbiter/test_probes.py"
python -B "$B/forensic_instances/check.py"
python -B "$Z/check.py"
python -B "$Z/test_omissions.py"
python -B "$F/test_ownership.py"
```

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler, curl and Bash for extraction. Supply the pinned parser, PDFium and records paths from [the witness instructions](../witness/README.md) and [binary record](../arbitration/REPEAT.json). Use an empty private WORK directory outside the repository. Native layout hashes incorporate run-specific summary fields such as timing and paths. Compare the numeric decisions and word evidence after a fresh parse. The following commands process the private FB-02 enclosure at C. They leave original sources in place.

```bash
set -eu
umask 077
BASE=$WORK/base
mkdir -p "$BASE" "$WORK/controls/pdfs"
git archive 020e02e21074eea367b10736b6187856561a561b tools/bench | tar -x -C "$BASE"
python -B "$C/run_all.py" "$BASE" "$WORK/lead"
for file in "$WORK"/lead/*/*.pdf; do
  name=$(basename "$file" .pdf)
  cp "$file" "$WORK/controls/pdfs/${name//_/}.pdf"
done
taskset -c 0-3 bash "$Z/frozen.sh" "$WORK/controls" "$WORK/native" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$F/identity_trial.py" --controls "$C" --native "$WORK/native" --baseline "$BASE"
for test in identity_trial census_trial composed ownership_trial; do
  python -B "$F/$test.py" --controls "$C" --native "$WORK/native"
done
```

For the publisher panels, use a new folder per run. The registered protocols supply source archive placement, independent verification and overlap commands. The following commands use the final reader. Earlier policies are listed in [frozen](frozen.json), [frozen2](frozen2.json) and [frozen3](frozen3.json).

```bash
for study in receipts10 receiptconfirm receiptlast; do
  P=$B/instance_$study
  ROOT=$WORK/$study
  NEW=$WORK/native-$study
  INDICES=$WORK/indices-$study
  sha256sum --quiet -c "$P/SOURCE.sha256"
  python -B "$P/prepare.py" "$ROOT"
  python -B "$P/verify.py" "$ROOT" | cmp - "$P/verification.json"
  taskset -c 0-3 bash "$Z/frozen.sh" "$ROOT" "$NEW" "$PARSER" "$PDFIUM" "$RECORDS"
  python -B "$F/grade.py" "$study" "$ROOT" "$NEW" --export "$INDICES"
  python -B "$P/lookup.py" --root "$ROOT" --layouts "$NEW/layouts" --indices "$INDICES"
done
python -B "$F/reconcile.py" "$WORK/receiptconfirm" "$WORK/native-receiptconfirm/layouts" "$WORK/indices-receiptconfirm"

WHOLE=$WORK/whole
taskset -c 0-3 bash "$Z/whole.sh" receipts10 "$WORK/receipts10" "$WHOLE" "$PARSER" "$PDFIUM"
for file in "$WHOLE"/pdfs/*.pdf; do
  taskset -c 0-3 python -B "$Z/context.py" "$WHOLE" "$(basename "$file" .pdf)" "$RECORDS"
done
taskset -c 0-3 python -B "$F/whole.py" receipts10 "$WORK/receipts10" "$WHOLE"
```

For each follow-up use the corresponding preparation and native commands above, followed by the commands below. Set study to receiptscale or receiptguard. The diagnostic applies to receiptscale and checks the pinned original receipt. The paired trial consumes the new receipt from that same extraction.

```bash
P=$B/instance_$study
ROOT=$WORK/$study
NEW=$WORK/native-$study
python -B "$P/probe.py" "$ROOT" "$NEW" > "$WORK/$study.json"
python -B "$F/caption_trial.py" "$study" "$ROOT" "$NEW" "$WORK/$study.json"
if [[ $study == receiptscale ]]; then
  python -B "$P/diagnose.py" "$ROOT" "$NEW" "$RECORDS"
fi
```

The [deletion replay](../../../tools/bench/forensic_receipts/gap_trial.py) consumes a private root with test-PANEL/layouts and test-PANEL/result. Revised projections and indices go under revised/PANEL where available. The [caption audit](../../../tools/bench/forensic_receipts/caption_audit.py) takes the scale trial native folder, then receipt-name=run-directory arguments such as current/grade-first and final-archive/parallel. It checks exact saved index digests, so it requires the original run files. Raw filings, layouts, extracted rows, the enclosure and the reference inventories stay outside Git.

The next independent tests should cover an actual missing prior title on an unfamiliar family, omitted accounts at statement boundaries, initials and aliases in issuer names, shared headings over consecutive tables and application-level refusal of incomplete monetary scope. The first deployment check is an end-to-end packaged query against two companies in a single filing, including an intentionally missing account.
