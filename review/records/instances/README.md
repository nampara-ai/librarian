# Printed ownership of financial amounts

This opt-in experiment runs after Finance arbitration. It preserves the checked input, produces a separate ledger and tests the account, physical row, period, signed decimal and printed evidence for each amount. The application and default parser remain unchanged.

The strongest result on new issuers was **845 to 929 exact assignments out of 947** across nine companies. Three pages improved. The frozen reader reached all 33 repeated-label targets and 441 of 449 negatives. It emitted six amounts under unrecognized descriptions and omitted twelve. All eighteen count as misses. On the last six companies the candidate tied the baseline at 537/605. A separate repair recovered the missing statement during development. Independent confirmation of that repair remains open.

## Design

The [plan](PLAN.md) and [confirmation record](LOCK.md) describe exposure boundaries. Source preparation used public native filings, independent of the reader's predictions. The source directories below contain sampling protocols, exclusions, reference builders, overlap checks and hashes. Issuer panels use additional companies. Continuations come from familiar reports with a known opening page. The key builders and the parser can share errors in the PDF text layer. Documents are convenience samples and amounts within a statement are correlated.

Each run used two parse jobs on four allowed CPUs. The parser, PDFium and records binary match the [previous binary fingerprints](../arbitration/REPEAT.json). The study fixes native records at 1c561fb966a9f331f4e8a2ff8471216d0faa8fa7 and the checked Finance projection at [bfe03ca](https://github.com/nampara-ai/librarian/commit/bfe03ca3a367c30e57ef2b76caac3d75826ecf16). The [paired comparison](../../../tools/bench/forensic_instances/paired.py) indexes both that projection and the candidate with the same physical ownership test. This isolates the effect of the repairs. These results cover native PDFs. They establish no OCR, throughput or competitive benchmark score.

The [ledger](../../../tools/bench/forensic_instances/ledger.py) hashes the source digest, page and sorted printed label and ordinal word IDs, texts and rectangles. Two occurrences of the same account retain distinct evidence even when the amounts agree. Address stability is scoped to the same source and word layout. A label lookup with multiple matches requires an explicit address. Any unresolved evidence in the selected row blocks lookup. The ledger preserves earlier table context when a neighboring heading cannot be attributed to the current schedule.

The [scorer](../../../tools/bench/forensic_instances/score.py) matches the physical label to an independently marked rectangle, description and period. It checks the signed amount against the original printed words inside the amount region. Every missed target remains in the denominator. Dashes have a separate false-claim count. The [first run files](first) preserve each policy and scorer fingerprint. The [run records](runs) include the paired comparison with the final frozen scorer, input fingerprints and intervention results.

## Exposure ledger

Each cell is a count of exact assignments. The last column uses the final frozen policy. For the first four rows it includes development on those pages. Opening pages are excluded from this table.

| Source and protocol | Targets | Prior | First exposure | Final policy |
|---|---:|---:|---:|---:|
| [10 issuers](../../../tools/bench/instance_fresh/PROTOCOL.md) | 1,033 | 808 | [808](first/fresh.json) | [1,033](runs/fresh.json) |
| [5 continuations](../../../tools/bench/instance_pages/PROTOCOL.md) | 192 | 166 | [166](first/pages.json) | [192](runs/pages.json) |
| [9 further issuers](../../../tools/bench/instance_replication/PROTOCOL.md) | 947 | 845 | [929](first/replication.json) | [947](runs/replication.json) |
| [4 further continuations](../../../tools/bench/instance_parallel/PROTOCOL.md) | 125 | 71 | [71](first/parallel.json) | [125](runs/parallel.json) |
| [6 final issuers](../../../tools/bench/instance_finalfresh/PROTOCOL.md) | 605 | 537 | [537](first/finalfresh.json) | [537](runs/finalfresh.json) |
| [4 final continuations](../../../tools/bench/instance_finalpages/PROTOCOL.md) | 135 | 135 | [135](first/finalpages.json) | [135](runs/finalpages.json) |

Reader freezes in row-pair order were [e90fe14](https://github.com/nampara-ai/librarian/commit/e90fe14eb964112f8853b433af76a9eab8dc7a2b), [6e9ec55](https://github.com/nampara-ai/librarian/commit/6e9ec55fb0740ae66c57bd2e4c536632261510ab) and [9366f48](https://github.com/nampara-ai/librarian/commit/9366f48671f9c3ed2064ad9d89bc6de9cfa3cb4e). Opening controls remained exact at 350/350, 320/320 and 387/387. The last continuations had all 35 negatives and all 11 repeated-label amounts exact, with zero claims in 27 dash positions. Each of those pages prints its own years.

## What changed

The [annual reader](../../../tools/bench/forensic_instances/annual_rows.py) checks full dates, amount edges, wrapped descriptions and omitted rows. A column of currency symbols can interrupt a row. Recovery requires printed numeric evidence with the correct sign. On the first ten issuers, repeated-label ownership moved from 45/68 to 68/68 in development. On the next nine, 24/33 became 33/33 on first exposure.

Virtu's headerless middle page has matching annual headings on both sides. Assurant has a harder break. Its second page omits the years and the amount centers move about 18 points as the number of digits changes. The right edges agree within about two points. The first pass missed the entire 47-amount continuation.

The [cross-page check](../../../tools/bench/forensic_instances/roll.py) requires compatible lanes and a unique contiguous run ending at the printed subtotal. Each column must reconcile exactly across the break, in order, with printed operands on each side. A literal dash contributes no operand. An unexplained blank invalidates the proof. The Assurant example connects nine earlier rows and five later rows across three periods. The subtotal supports period ownership. Every released amount still needs its own source evidence. Two further currency gaps could then be resolved from printed words. Transfer to fresh headerless statements remains an open test.

The [arithmetic attacks](proof-test.json) rejected 43 individual last-place changes and two period swaps. Two compensating edits passed arithmetic together. The independent source check caught the altered pair. The [interventions](../../../tools/bench/forensic_instances/intervene.py) across the six panels and [three related pages](leader-mut.json) rejected 112 same-description swaps, 55 reversed headings, 40 wrong layouts and 12 subtotal sign flips. All 61 ambiguous bare lookups refused a selection and the corresponding explicit lookups succeeded. These are constructed tests.

## Separate experiment on dot leaders

VICI page 85 accounts for all 68 misses on the final issuer panel, including 35 negatives. The extractor treated the dotted lines between account names and amounts as a fourth column. All 118 dash positions on this panel remained unclaimed. The [separate reader](../../../tools/bench/forensic_instances/leaders.py) requires multiple long runs of differing lengths attached to the printed labels, aligned endpoints, an otherwise empty column and agreement between the remaining lanes and annual headings. It checks for conflicting tables. This path stays outside the frozen policy.

The [first repair](leader/development1.json) reached 598/605. Three wrapped captions still cost seven amounts. Checking the preceding physical line brought the [development replay](leader/development2.json) to 605/605. It refused 52 substitutions with numeric, dash or short punctuation tokens and 13 detached marks.

After [freezing the pilot](https://github.com/nampara-ai/librarian/commit/0c975bde9a5a36229300d6b6f0db8659854dbd02), three previously unscored pages from familiar reports yielded [271/271 in both paths](leader/transfer.json), including 42 amounts under repeated descriptions. Neither path made a dash claim. Two Masco statements with uncaptioned subtotals were excluded during [reference preparation](../../../tools/bench/instance_leaders/PROTOCOL.md). The new pages produced no natural activation. [Injecting the failure](projection-test.json) into two eligible projections recovered 102 amounts on one page and left the other unchanged. The [archived sweep](leader/sweep.json) found zero additional projection changes in 1,366 document entries over 14 panels. Independent natural activation on unseen reports is the outstanding requirement for promotion.

## Earlier controls

The [grouped heading study](../../../tools/bench/instance_spans/PROTOCOL.md) repaired a false parent caused by a caption crossing an unruled column boundary. On the authored counterexamples, exact ownership moved from 954 to 984 of 1,260, with 276 withheld. A newly authored payroll test exposed nine wrong owners at 83/116. Checking caption continuity first produced 116/116 on replay. The independent utility control stayed at 110/110.

The [core comparison](controls.json) preserved 12 of 14 archived signed projections byte for byte, including 200 DP and 507 ParseBench text documents. The two differences were the counterexamples and the 503-document ParseBench table set, where 19,070 emitted amounts became 19,088. Those 18 additions are ungraded. The standard suites were used as aggregate change detectors. No official suite metric was calculated.

[Older issuer references](prior-grades.json) retained 5,327 exact amounts under their earlier evidence contract. Those older targets lack the new independent physical label boxes. Separately checked supplementary schedules account for [11](fiscal-supplement.json) and [9](hard-supplement.json) additional signed amounts. Their manually chosen bands were established after inspection. These checks stay separate from new-company results.

## Reproduction

From repository root, Python 3.12 can reconcile the saved records without downloading the reports. This verifies internal consistency and file hashes. Full extraction requires the public sources and pinned executables.

```sh
set -eu
export PYTHONPATH="$PWD/tools/bench"
X=tools/bench/forensic_instances
python -B "$X/check.py"
for m in tools/bench/instance_*/SOURCE.sha256; do sha256sum --quiet -c "$m"; done
```

For a new extraction follow the linked panel protocol to create a private WORK directory. Use the specified PyMuPDF, Poppler, blake3 and source acquisition tools. Set PARSER, PDFIUM and RECORDS to the executable and library paths. NEW must be an unused path. Use the reader freeze for the appropriate first exposure. The commands below use the final policy on Linux.

```sh
taskset -c 0-3 bash "$X/replay.sh" finalpages "$WORK" "$NEW" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$X/intervene.py" "$WORK" "$NEW/layouts" "$NEW/result"
python -B "$X/paired.py" finalpages "$WORK" "$NEW" "$NEW/result"
```

Prepare DOTWORK from the separate leader protocol and set DOTNEW to another unused path.

```sh
taskset -c 0-3 bash "$X/leaders.sh" "$DOTWORK" "$DOTNEW" "$PARSER" "$PDFIUM" "$RECORDS"
```

Keep source PDFs, keys, layouts and row-level output outside the checkout. The repository carries code, manifests, hashes and aggregate receipts.
