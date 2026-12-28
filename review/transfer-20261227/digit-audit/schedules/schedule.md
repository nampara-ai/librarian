# Independent schedule replay

Root's schedule change af6d684 follows 2ea807b, the merge of Studio's second-reading work. It uses printed headings, short rules, repeated period labels and the alignment of amount columns to recover table boundaries. It also handles a stacked heading whose rows lost their separation.

I compiled the Rust layout modules from each Git archive on Linux with the same compiler, project optimization level 0 and cached dependencies. I passed the same stored page inputs into both versions of layout::reconstruct and layout::markdown, retaining furniture and page markers. This isolates the layout code. Both sides inherit any extraction errors. No PDF was opened by the replay itself.

## Labelled checks

All 74 previous transfer files produced identical Markdown and reconstructed document JSON across the pair. Those 721 pages yielded 576 tables on each side. The former labelled row checks tied at 255/320, including 62/93 legal, 79/96 official, 71/84 financial and 43/47 scientific rows. Period alignment tied at 65/96 official and 60/84 financial rows. The paired panel of 48 synthetic tables stayed at 1,328/1,776 correct amount associations, 448 misses, zero measured wrong values, and 28 exact tables. These are regression checks using previously inspected data.

The ten fresh public reports added 411 pages and 345 tables. The 165 financial development pages added 299 tables. Both supplementary groups produced identical reconstructed documents and Markdown across the pair.

## Model-assisted checks

The 35 stored standard OCR projections and 36 alternate layout projections yielded the same 93 tables, reconstructed documents and Markdown across the two revisions. The two groups reuse 30 source pages. They include six raster controls, three earlier developer diagnostic pages and two financial OCR slices. On each route, both revisions produced a different Markdown table for Ireland page 7 from the older 894abf5 CLI. Their outputs agreed with each other.

## Interpretation

Across the stored evidence, 1,368 page projections and 1,313 tables tied. These projections include repeated source pages. They support a narrow regression check. This sample contains no measured improvement attributable to the boundary code. A positive transfer claim needs fresh examples where the original layout visibly merged distinct statements, plus controls that should stay together. Verify exact label, column period and signed amount associations inside each schedule.

## Reproduction

Use the Kepler transfer scratch directory. Set E to the absolute review/transfer-20261227 checkout path. Build replay.rs from E as an example in each separate archived librarian-core checkout with Rust 1.96. Pass the two binary paths to schedule_replay.sh, parent first. The experiment used a direct rustc harness importing the layout modules with the same serialization and render settings as replay.rs.

The script expects the original source inputs, corresponding truth files and layouts in out/PROFILE/GROUP. The bounded-fast runs are from 428391b. The ten new public originals use group fontblind. Financial development files use fontbench. Fixed-standard uses 546ad4e for fontsprobe. Bounded-standard uses 428391b for realocr. The original 894abf5-layout and 894abf5-standard folders come from the transfer run. Each destination is single-use.
