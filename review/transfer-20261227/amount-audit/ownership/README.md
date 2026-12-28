# Physical cells and sign ownership

**Keep this as a review command.** The best evidence is for numbers enclosed by printed rules. Sparse columns, ambiguous signs and incomplete readings still need human review. The default parser and financial records receive no changes from this option.

```sh
librarian audit-digits statement.pdf --amounts --cells --pdfium "$PDFIUM"
```

Each proposed spelling and each unchanged reading carries its source glyph indices, the subset of sign indices, a bounding box for the run and separate estimates for the four cell edges. The edge methods distinguish strokes from alignment, empty space and margin estimates. Use the original page for review. These rectangles describe geometry. A page can contain monetary values, dates, note references and identifiers with indistinguishable spelling.

## Where it works

On [three previously unseen reports](edges/public/README.md), both readers spelled all 45 intact amounts correctly. The third reader at 600a586 placed all four edges within one PDF point on 45/45, up from 33/45 at 5523da5. All twelve gains came from the Colombian oversight report. [Independent inspection](edges/FULL_CELLS.md) checked 180 edge coordinates and all member and sign indices. The final build at 94afdc5 preserved those 45 results. The panel has 28 compact negatives and 17 unsigned amounts. No mapping damage was injected into these three reports.

The same [locked test](edges/PLAN.md) used 100 newly generated positions in five designs, each repeated under seven character maps. Of 588 fully ruled placements, both versions read 437. The number with correct spelling and four edges within one point rose from 237 to 437. It includes 85 readings from 112 merged placements, up from five complete boxes. Across the 84 distinct fully ruled positions in the clean variant, the final reader got 77 complete, withheld four standalone dashes and withheld three numbers. Every one of the 34 fully ruled positions with a sign horizontally closer to the other cell's digits was correct in the clean variant. Eleven of those had staggered baselines. See [per-position results](edges/results/final_authored.json) and [neighbors](edges/results/final_neighbors.json).

**Partial rulings regressed.** Out of 84 partially ruled placements, 35 were read. Four-coordinate matches fell from 17 to five. Twenty open placements were read out of 28 and none had a matching full box. Intended boundaries in blank space can be visually indeterminate. A missing edge should stay explicit. Avoid treating an inferred gap as a printed separator.

Across all five designs the change-only baseline recovered 50/565 damaged placements with one wrong sign. Cell mode recovered 381/565 with 184 withheld and no wrong proposal in the scored positions. It lost one formerly correct proposal. The 135 intact placements had zero alerts. The separate shifted pass recovered 461/565, with two formerly correct proposals lost. The third and fourth readers gave the same scores here. Never choose the better mode by looking at a label. [Paired results](edges/results/summary.json) and [final replay](ink/replay3.json) include all the positions in their totals.

## The sign failures that changed the design

1. The [first frozen test](FIRST.md) raised correct proposals from 47 to 60 on 98 damaged public amounts. The prose in a definition triggered a false trailing minus. The second pass treats explicit long dashes as ambiguous. The [replay](replay/summary.json) scored 66/98.
2. The [next five reports](transfer/public/README.md) originally scored 53/77. **Two labels were wrong.** The reference boxes omitted a minus one line above the number. The corrected score for that version is 51 exact, two wrong signs and 24 withheld. Of 259 additional ungraded proposals, inspection found ten further omissions. All twelve failures also appeared on intact PDFs. Every selected character agreed with the original at its own index. The missing signs had no selected index. See the [visual audit](transfer/OUTSIDE.md), [original results](transfer/results/summary.json) and [corrected comparison](edges/visual.json).
3. The third reader checked the whole ruled cell for unclaimed characters and checked behind currency symbols. It withheld all twelve known failures. A further [144-position challenge](edges/wrapped.json) found 36 missed negatives drawn as paths above or below the run and 18 fragmented wrapped numbers. Outside the 45 public labels the reader also returned the last digit of a wrapped 146,126,012,008 by itself.
4. The fourth reader checks horizontal strips for unexplained ink, follows the walls across baselines and requires a physical box for a single digit. The [same 144 cases](ink/retested.json) now have 36 exact controls and 108 abstentions. The isolated final digit disappeared. These are development replays.

An independent author then supplied [six new sheets with 108 positions](ink/README.md). The [third version](ink/prior.json) got 23 exact, 24 wrong and 61 withheld. The [fourth](ink/final.json) got 23 exact, zero wrong and 85 withheld. Its 23 correct readings are ordinary controls. It withheld one other control and all 84 challenge positions, including both kinds of wrapped number. The 24 avoided errors were all wraps. The independently drawn strokes in this set sat alongside the digits. Both versions already withheld them. Independent transfer for paths above or below a number remains unmeasured.

## Final development replay across publishers

The first two panels use actual financial reports with controlled ToUnicode damage. The paired pages retain their printed appearance under two renderers. These trials measure recovery from injected mapping faults. Their selection, repeated layouts and deliberate concentration of difficult cases preclude a population accuracy estimate. The study retains missed entries, unsafe outputs, negative controls and manual corrections.

| Panel | Change-only exact | Final exact | Gained | Lost | Withheld | Outside proposals |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [First seven publishers](ink/replay1.json) | 47/98 | 61/98 | 24 | 10 | 37 | 695 |
| [Next five publishers](ink/replay2.json) | 22/77 | 49/77 | 29 | 2 | 28 | 179 |

On the second panel the final reader kept 20 old correct answers. Its 49 exact include 14/17 compact signed, 14/26 wide negatives, 21/32 plain and 0/2 wrapped negatives after [visual correction](ink/visual.json). Both lost positives came from Burjassot. The wide negatives split 14/14 in the ruled Subred Sur table and 0/12 at Hospital Regional de Duitama, where columns were open. Those are two publishers with many differences. Each report represents one layout. Final exact counts in source order are 13/16, 10/14, 4/12, 4/17 and 18/18. The two panels contain 874 proposals outside the scored labels at the final revision. No page-wide precision claim follows from the labeled results.

The clean extracts had 47/48 and 42/48 correct unchanged readings, with the rest withheld. There were zero proposed changes on the 13 unmodified control documents. Of 280 pages, six rotated pages were skipped and 231 pages yielded at least one reading. A silent page gives little evidence of correctness. The separate generated runs on those panels recovered 260/557 and 322/567 damaged placements. Repeated mappings share the same geometry.

## Engineering handoff

The [cell implementation](../../../../crates/librarian-native/src/parse/witness/cells.rs) reads glyph geometry and page pixels. It uses local rules, neighboring rows, glyph shapes and paired parentheses. It has no access to target amounts, document IDs, issuer names, reference rectangles, financial totals or the scoring programs. Reviewers should compare the physical field with the proposed sign and the row assigned downstream. The next experiment should require independent row and column agreement for open fields, and reserve fresh examples of split currency, wrapped text and graphics-only signs. Treat unresolved candidates as review items.

The native suite passed 78 tests on Linux. [Fast output](ink/parser.json) matched the bcd14f0 baseline on 146 single-page inputs across all four panels. CLI checks covered incompatible options, page selection and the existing amount command. See [reproduction instructions](RUN.md), the [first lock](PLAN.md), [second lock](transfer/PLAN.md), [third lock](edges/PLAN.md) and [fourth lock](ink/PLAN.md). Public input recipes include URLs and digests. Keep the downloaded documents and raw renders local.

### Branch compatibility

At the last integration check, Git produced clean merge trees against main 86d5a88, source-bound records 1c561fb, Brunel a90d35a and the ledger branch ab936c1. These were textual checks. Runtime compatibility still needs a combined build. Brunel's [independent column pass](https://github.com/nampara-ai/librarian/blob/a90d35a/docs/BRUNEL_COLUMNS.md) declines ambiguous placements and detached signs. Use its column agreement as an independent check on ownership in a future trial.

The [tabular digit branch](https://github.com/nampara-ai/librarian/commit/a97b5d8) has a conflict in the earlier native parse.rs loop. It adds a tabular digit catalogue and per-word evidence where Kepler already tracks named digit readings and consumed character ranges. Reconcile which reader owns each PDFium index, preserve raw provenance and prevent two replacements of the same character. Check all Word constructors for both evidence fields. The older determined-tesla branch at 9c753f5 also conflicts in CLI files.

For a focused review, compare [bcd14f0 through 94afdc5](https://github.com/nampara-ai/librarian/compare/bcd14f0...94afdc5). The new cell changes touch witness/amounts.rs, witness/cells.rs and the CLI. They depend on the existing Kepler witness and amount modules. The conflicting native parse.rs edits predate this range. No peer branches were merged.
