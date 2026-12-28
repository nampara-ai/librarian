# Segmented dimensional inspection registers

## Frozen study

This is a new prospective synthetic control for changes to native ruled-table extraction. The study author designed the inputs independently of the implementation and used the stated requirement for partially ruled grids. The engineering team had frozen the revised guard before trial execution. The author knew the earlier ledger trial outcomes. The prospective lock covers these files, the new truth manifest and every PDF digest. After the first evaluation, retire this collection from blind use.

A new generator draws 54 single-page PDF files with PyMuPDF and native Times, Helvetica and Courier fonts. The positive documents contain dimensional deviations for machined parts in micrometres, grouped by inspection station. Each station spans two identical year labels repeated across groups. The row stub spans both header levels. Printed signed decimals include minus signs, parentheses and repeated magnitudes. Deterministic shuffled part names and new values give each register distinct content. A preflight reconstructs every table cell from extracted text. Separate checks validate grid occupancy, the entire header hierarchy, signed decimal interpretation and mock perfect and corrupted projections.

Three templates each contain all 16 combinations of four binary rule factors. Bits in pattern summaries specify top edge, header separators, bottom edge and interior horizontal lines, in that order. A 1 enables a set of segmented rules at the designated position. Some interior lines intentionally omit the row stub. The rails template uses continuous verticals and segmented horizontal strokes, the ticks template uses independently broken vertical and horizontal pieces, and the bare template uses filled horizontal strips without verticals. Each factor level contains 24 positive documents and 1,472 targets. Values and row order vary among patterns. Template comparisons also vary typeface, geometry and row count.

The 48 positive registers contain 2,944 readings, including 1,365 negatives. The six additional controls contain a memo, checklist, boxed instructions, approval stamps, a calibration drawing and numbered steps. The scorer treats any table emitted on these controls as a false detection.

## Measurement and guard

Run both commands directly on each source and its own new layout. Reuse the earlier ledger source-identity procedure. Resolve contributing word centers to the known printed cells. Evaluate each intended reading once by its source ID in precedence order. Zero linked figures is omitted. Duplicate or mixed claims and contradictory row or header evidence are wrong owner. A signed decimal or unit-symbol mismatch is wrong value. Partial row label or incomplete ordered heading evidence is incomplete. Exact requires correct signed value, row label and full ordered group-to-year path, with matching source cells. Collapse whitespace in text. A separate strict score also requires the original row and column. Exact cell counts require matching spans, position and normalized text. Control detection, split/merged tables, unmatched tables, untraced emissions and absent tables are counted independently.

Each paired comparison tracks changed source IDs and the number of pages that regress for each diagnostic. The regression guard requires zero lost exact targets, zero transitions into a different wrong-owner or wrong-value class and zero newly omitted targets. It also requires no per-page increase in false control detections, untraced figures, unmatched tables, merged tables, split tables, absent tables, incorrect value/header/row flags, or conflicting, erroneous or incomplete targets emitted by individual tables with an empty review array. Exact cell, span and strict-address counts must hold or improve on every page. A clean gain additionally requires some newly exact targets. Review load and aggregate coverage are reported separately. Residual errors within an unchanged status and diagnostic count can still exist.

The review audit counts table-local emission claims. The primary outcome tracks actual source targets at the document level. A cross-table duplicate can affect these views differently. Topic-specific support for micrometres does not enter the score. The source uses a unit statement in prose and plain decimal cells.

## Replay

Run from this directory with CPython 3.12.16, PyMuPDF 1.26.6 and blake3 1.0.12 on Linux. Use fresh private folders.

```sh
python -B create.py "$PRIVATE/corpus"
python -B verify.py "$PRIVATE/corpus"
python -B run.py --corpus "$PRIVATE/corpus" --work "$PRIVATE/experiment" \
  --pdfium "$PDFIUM" --arm rootplus="$ROOTPLUS" --arm candidate="$CANDIDATE" --arm guard="$GUARD"
```

Each source gets its own parse process with a single worker, word references, plain text, retained furniture and a separate output directory. The driver requires one fresh, successful attempt per document with zero OCR or structure-model pages and no warnings in the parse receipt. A separate records process checks the expected layout digest. The runner verifies source and layout identities, executable pins and source accounting. Failures abort the trial. Timings aggregate 54 individual process invocations in fixed order and include startup.

These are 48 positive layouts sharing three related templates and six geometric probes. Results are descriptive. This challenge cannot determine error prevalence, general effectiveness on real ledgers, performance on scans, or standings on an external benchmark. Independent production documents remain necessary.
