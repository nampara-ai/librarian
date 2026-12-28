# Automatic arbitration for signed accounts

The experimental reader makes one decision per region from the native records, the Finance projection and the original Fast layout. It can also reconstruct an assignment from the page when both projections miss it. The source of every signed value remains in the layout. The implementation lives in [tools/bench/forensic_arbiter](../../../tools/bench/forensic_arbiter). The shipping Rust commands and defaults are unchanged.

See [study plan](PLAN.md), [final confirmation protocol](LOCK.md) and [measurements](results). The first four rounds informed development. The final confirmation uses fixed code on additional sources. All corporate and federal samples use selected native PDF pages. The experiments measure signed ownership, with separate reporting of out-of-key output. They give no estimate of accuracy on scans, whole reports, unrelated layout families or the general population of financial documents.

## Frozen confirmation

The [lock](https://github.com/nampara-ai/librarian/commit/31e7c41efe74334a57274edda12efc371e2e40d7) preceded the independent confirmation runs. Source preparation used the publisher pages and earlier protocols without reader predictions. There were no reader changes between the lock and these scores. The executable and code digests match the previous round. Verification changed zero records on the new pages. Both raw and checked results appear in the receipts.

| New pages | Targets | Finance | Root | Checked | Correct negatives | Emissions outside primary key |
|---|---:|---:|---:|---:|---:|---:|
| [Seven companies](results/confirmation/locked.json) | 737 | 562 | 736 | 737 | 333 / 333 | 5 |
| [BEA direct investment, Q3 2023](results/confirmation/lockedgov.json) | 744 | 648 | 0 | 744 | 169 / 169 | 0 |
| [BEA direct investment, Q3 2025](results/confirmation/lockedgov.json) | 734 | 648 | 0 | 734 | 179 / 179 | 0 |

Across those two contracts the checked output matched all 2,215 eligible signed amounts, including 681 negatives. All 152 monitored nonnumeric slots stayed empty. The 11 pages come from nine publications, including two releases of the same series. The row counts are correlated. This test establishes a complete result on these particular eligible keys. It leaves open whether new layout families, duplicate labels and whole statements will work.

The [company protocol](../../../tools/bench/arb_locked/PROTOCOL.md) lists every attempted report, the five failed acquisitions, both transcription checks and the seven included statements. Of 742 emitted amounts, all 742 agreed physically, five had repeated labels outside the unique ownership test, and zero were unlocated. The system kept all 562 shared successes, all 174 correct assignments exclusive to Root, and one new assignment. It made zero claims in 81 monitored dashes and one true blank.

The additional assignment is on [Jacobs Solutions, PDF page 88](https://s205.q4cdn.com/384284279/files/doc_financials/2025/q4/e293d33b-a128-4061-aed0-f873429778c4.pdf#page=88). The 2023 column shows a parenthesized 155,728 on the cash adjustment for assets held for spin. The statement reports thousands of dollars. The values in the other two years are dashes. Layout words 464 and 465 supply the currency mark and the complete signed token. The dated column path ends September 29, 2023. As an independent manual check in printed units, 929,445 minus 155,728 equals 773,717. Both baselines left that key unresolved.

The [federal protocol](../../../tools/bench/arb_lockedgov/PROTOCOL.md) uses four pages of Table 6 with a separate published workbook. The prior transaction scorer ran unchanged. Every amount matched its source line and heading path, and all 70 withheld positions stayed empty. The [recurrence audit](../../../tools/bench/arb_lockedgov/recurrence.json) found 494 identical earlier facts, all on the 2025 release. The remaining 984 federal targets comprised 738 new keys and 246 revised amounts at known keys. All 744 figures on the 2023 release qualified as new or revised. These tests cover a familiar table design across time.

## First exposure in the four development rounds

Each row links to the first result for that panel. Reader revisions occurred between rounds. The sum tracks the history of this work. It combines several different decision policies. The last column gives the subsequent in-sample result with the final verifier.

| Company cash flows | Pages | Eligible | Finance | Root | First decision | Checked replay |
|---|---:|---:|---:|---:|---:|---:|
| [Initial issuers](results/initial/fiscal.json) | 14 | 1,430 | 1,357 | 1,420 | 1,423 | 1,430 |
| [Difficult layouts](results/initial/hard.json) | 6 | 520 | 369 | 464 | 451 | 520 |
| [New issuers](results/second/repeat.json) | 14 | 1,352 | 1,262 | 1,128 | 1,330 | 1,352 |
| [Additional issuers](results/third/close.json) | 12 | 1,137 | 1,035 | 1,129 | 1,118 | 1,137 |
| Total | 46 | 4,439 | 4,023 | 4,141 | 4,322 | 4,439 |

The primary corporate key is a unique normalized account and its printed fiscal year on that page. Exact supported credit requires the signed value with source evidence. A missing assignment counts against the denominator. The first decisions left 117 eligible keys unassigned. They scored below Root by 13 and 11 on two panels. The second round illustrates the complementary coverage directly. Both readers had 1,068 correct in common. Finance alone had 194 and Root alone had 60. Arbitration retained all three groups, recovered eight additional assignments and missed 22.

The [replay](results/final) retained every eligible correct assignment from each reader and recovered 96 that both missed. All 2,018 eligible negatives matched. The reader made zero claims in 393 monitored dash positions. It emitted 166 claims outside the primary key. The reference excludes 146 targets with repeated normalized labels. The physical check could not locate 20 emissions. The perfect eligible score leaves those risks open. See the individual contracts for [initial](../../../tools/bench/arb_fiscal/PROTOCOL.md), [difficult](../../../tools/bench/arb_hard/PROTOCOL.md), [second](../../../tools/bench/arb_repeat/PROTOCOL.md) and [third](../../../tools/bench/arb_close/PROTOCOL.md) groups.

| US Bureau of Economic Analysis | Pages | Eligible | Finance | Root | First decision | Checked replay |
|---|---:|---:|---:|---:|---:|---:|
| [International transactions](results/initial/economic.json) | 24 | 10,174 | 9,024 | 0 | 9,621 | 10,174 |
| [Quarterly GDP](results/second/quarterly.json) | 24 | 13,568 | 0 | 0 | 0 | 13,568 |
| [Investment position](results/third/beyond.json) | 10 | 3,787 | 1,064 | 0 | 1,064 | 3,787 |
| [Other vintages](results/final/temporal.json) | 5 | 2,063 | 818 | 0 | 1,938 | 2,063 |
| Total | 63 | 29,592 | 10,906 | 0 | 12,623 | 29,592 |

These tests use the publisher's workbook and the printed page. The scorer checks signed value, line, account, ordered heading path and physical ownership. Root's zero is the score of the declared records projection under this contract. It says nothing about its raw text recall. The quarterly test initially produced zero figures across all arms. Repeated header groups required recovery of the complete period and unit path. The first transaction run had 378 physical ownership errors. The first investment-position run had 1,288 and claimed 32 nonnumeric slots. A shared heading error can invalidate an entire column.

The fourth round recovered 1,709 of 1,709 on the four historical pages and 229 of 354 on the later page. There were 69 physical owner errors and 56 omissions. The system also treated 252 repeated right-margin row numbers as amounts. After inspection I added a verification pass. It identified the redundant ordinals, attached two header notes and one account note, and restored 56 decimal amounts from printed words. The final replay matched 4,531 negatives, made zero claims in 1,229 monitored nonnumeric slots and emitted zero values outside the federal key. The other vintages result before that change remains under scores. The later result appears under checked_scores.

The [transactions](../../../tools/bench/arb_economic/PROTOCOL.md), [GDP](../../../tools/bench/arb_quarterly/PROTOCOL.md), [positions](../../../tools/bench/arb_beyond/PROTOCOL.md) and [time split](../../../tools/bench/arb_temporal/PROTOCOL.md) protocols specify exclusions and source pairing. Repeated releases can have the same templates and even the same historical values. The independent unit of evidence is closer to a document family than an amount.

## Reader and controls

1. [run.py](../../../tools/bench/forensic_arbiter/run.py) loads the source and layout identities and calls records with the expected layout digest. The native binary was built at 1c561fb966a9f331f4e8a2ff8471216d0faa8fa7. Its git tree 490be6662df475263c851b116fa0f218797e5470 matches 86d5a88d24704bfdb9b376d01370d8bf235bc52d. The native arm projects its declared records. Finance at 3ab3688f124f73aa324d61a6f2d339ab872cc15d already uses native evidence. The two baselines share inputs and can share errors.
2. [election.py](../../../tools/bench/forensic_arbiter/election.py) examines overlaps by source words. [evidence.py](../../../tools/bench/forensic_arbiter/evidence.py) checks recurrent numeric lanes and builds the ordered paths from the printed heading spans. The election checks prior signed cores, heading continuity, wrapped labels and conflicts across tables. It retains previous titles, units and held words on replacements. The source name, issuer, key, benchmark, answer and scores play no role in the election. The policy uses the native layout and CPU arithmetic. No model training was involved.
3. [fragments.py](../../../tools/bench/forensic_arbiter/fragments.py) and [continuity.py](../../../tools/bench/forensic_arbiter/continuity.py) address split annual schedules and displaced cells. [folio.py](../../../tools/bench/forensic_arbiter/folio.py), [mirror.py](../../../tools/bench/forensic_arbiter/mirror.py) and [ruled.py](../../../tools/bench/forensic_arbiter/ruled.py) use printed line numbers, paired margins, rules and repeated column evidence. A row number can locate the boundary of a wrapped description. The verifier checks a redundant index against the opposite side before removing it from the amount columns.
4. [recheck.py](../../../tools/bench/forensic_arbiter/recheck.py) and [strips.py](../../../tools/bench/forensic_arbiter/strips.py) revisit signs on selected and fallback tables. They check physical dividers and row membership independently of the original text stream. Uncertain amounts can remain withheld. A second [verification pass](../../../tools/bench/forensic_arbiter/certify.py) is restricted to one page with one numbered schedule and no withheld tables. It checks printed note definitions, enclosing marks and aligned decimal words. The pass preserves the decision artifact, recomputes checks for revised tables and validates the evidence again. The raw decision files were byte-identical to the checked projection on 27 of 29 replay panels. Changes affected five temporal pages and one position page.
5. The harness checks source and layout hashes, signed evidence and reuse. It fingerprints reader code and the records binary across each run. [Replay](../../../tools/bench/forensic_arbiter/replay.sh) also checks the parser, PDFium and scorer before and after extraction. All comparison arms use the same layout bytes within a run. In a [fresh five-PDF replay](REPEAT.json) all five normalized layouts and all twenty projections matched. Timing fields changed the layout hashes. The normalization removed summary timing from layouts and the resulting layout digest from projections.

### Controlled falsification

| Authored panel | First exact | Initial polarity errors | Final exact | Final abstentions |
|---|---:|---:|---:|---:|
| [Moving vertical dividers](results/final/adverse.json) | 1,000 | 224 | 1,280 / 1,280 | 0 |
| [New fonts and boundary conditions](results/final/interventions.json) | 692 | 25 | 905 / 1,224 | 319 |
| [Horizontal dividers](results/final/lastmarks.json) | 594 | 78 | 760 / 1,248 | 488 |

The paired tests move the boundaries around stationary marks. The final reader had zero polarity and ownership errors on the claims it emitted in these three panels. On the second panel, stronger holds reduced coverage from [921](results/third/interventions.json) to 905. The [earlier counterexample suite](results/final/counter.json) still has one wrong owner, 11 incomplete emissions and 294 missing amounts out of 1,260. These risks preclude automatic acceptance of every record.

### Cross-suite retention

[Source retention](RETENTION.json) compares page, signed value, format and exact word IDs as a multiset within each document. The 200 DP-Bench documents kept 432 claims. The 507 ParseBench text documents kept 18. The 503 ParseBench table documents retained 18,928 signed source claims and gained 142. Of the retained claims, 921 changed row label or heading path across 14 documents. Their correctness remains unknown. This check measures changes to projected records. Official benchmark metrics and CPU speed comparisons were outside its scope.

### Reproduction

The [first](results/initial), [second](results/second), [third](results/third) and [fourth](results/final) directories contain 104 panel receipts, including repeated controls. Reader versions were frozen at [V1](https://github.com/nampara-ai/librarian/commit/2584d78285c9e73f225d9968b8b4b7554f4e0bc8), [V2](https://github.com/nampara-ai/librarian/commit/57bd81440bc1a8e72a773a3b24cf0ab8ac92f604), [V3](https://github.com/nampara-ai/librarian/commit/150d337c50f0c8bab22ec4882b58f90dc8896085) and [V4](https://github.com/nampara-ai/librarian/commit/3b2a6593dca84328178689417d934f1441cac846). The [verification pass](https://github.com/nampara-ai/librarian/commit/7df140c0061eea0902d72b5aac070863a96f1b7d) followed V4. The receipts preserve baseline fingerprints and scoring results across revisions. Raw PDFs, keys and projections stay outside the repository.

Run from the repository root. The first checks reconcile published aggregates and fingerprints without downloading source material. For a PDF replay, use the selected panel protocol to populate a private input directory, including pdfs and truth.json. Supply paths to the parser, PDFium and the native records executable. The destination must be new.

```sh
set -eu
umask 077
A=tools/bench/forensic_arbiter
python -B "$A/check.py"
python -B "$A/test_probes.py"
for list in tools/bench/arb_*/SOURCE.sha256; do sha256sum --quiet -c "$list"; done
taskset -c 0-3 bash "$A/replay.sh" temporal "$WORK" "$DEST" "$PARSER" "$PDFIUM" "$RECORDS"
```

The replay command writes the native, finance, decision and checked projections, their scores, the paired comparison and the executable hashes. The measurements use selected CPU cores and two parser jobs. Multiple projections and subprocess startup make this an evaluation harness. A production implementation would need separate measurements of throughput, memory, full-report boundaries, OCR inputs and the review queue.
