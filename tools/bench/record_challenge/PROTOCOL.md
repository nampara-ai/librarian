# Crossed native ledger challenge

## Prospective design

An independent author generated these inputs and the scoring code before observing any parser output or seeing prior fixtures. The author used the public CLI and record field definitions. The parent engineer received a summary of the stress dimensions and counts. The lock binds the protocol, code, full source references and individual PDF digests. A hash supports replay and change detection. Prospective timing relies on the logged exchange of that lock before scoring. Treat this entire challenge as development data after the first evaluation.

One drawing program lays out 16 financial designs and four non-table controls. Each has eight renderings with fixed amounts, words and positions. Drawing changes include independent segments, a compound stroke, rectangle outlines, individual and grouped filled bars, shortened ends, shading and reverse paint order. In the horizontal-only design the rectangle case uses thin strips. Control pages carry a title frame and may have section boxes or checkboxes. A table prediction anywhere on one of those pages counts as a control failure.

The 160 one-page English PDFs contain 152 intended tables, 10,232 nonempty cells, 576 nonempty spanning cells and 7,208 numeric targets. There are 901 distinct numeric addresses across the 16 base designs. Negative amounts occupy 2,192 rendered targets, wrapped labels 712, and subtotals or totals 224. These subgroups overlap. Cases cover asymmetric and three-tier headings, sparse entries and header groups, vertical gaps, repeated years, duplicate values, identical names, two aligned panels, and separate stacked statements with and without intervening prose. A PyMuPDF preflight checks all table text against the generator's cells by word center. Separate tests reconstruct the grid and totals, require perfect mock records, then inject sign, source, label, header, merge, duplicate and omission errors.

## Primary outcome

Each target is a monetary cell identified by page and source cell ID. Each emitted figure cites contributing record cells. Their page word indices resolve to word centers inside the original cells. Only these links can identify a target. Value equality alone earns no credit. A figure linked to zero monetary cells is counted separately as untraced. Each expected target gets one status in the following precedence order.

1. Omitted means zero emitted figures linked to the target.
2. Wrong owner means duplicate claims, mixed source cells, a contradictory label or header source, a reordered full header path, or a leaf anchor inconsistent with its column. This is a provenance conflict measure. Duplicate claims count here even if the repeated decimal agrees.
3. Wrong value means a different exact signed two-place decimal or unexpected currency symbol.
4. Incomplete means absent or partial row or header evidence, including mismatched text where the available source anchors agree.
5. Exact requires one matching signed amount, the complete source-linked row label and the full ordered group-to-leaf path with matching text. Whitespace collapses for text comparisons. This semantic score tolerates row or column renumbering.

Secondary counts retain overlapping error flags. Exact-at-address additionally requires the original row and column index. Exact printed cells match their source, text, position and both spans. Totals with role require a correct semantic amount and the total tag. Merges count predicted tables covering two source tables. Splits count source tables touching two predicted tables. Fully exact pages require every monetary target exact, zero untraced figures and one-to-one table membership. Macro accuracy averages the 16 positive design fractions equally. Cross-paint stability counts original target IDs correct in all, some or zero encodings. Absent counter keys represent zero.

Each pair compares the same source IDs. A clean gain requires an increase in exact targets, zero lost exact targets, zero new wrong-owner or wrong-value statuses and zero pages with a higher count of control failures, untraced figures, unmatched tables, splits, merges or absent tables. Review other diagnostics independently. This gate does not inspect changes inside an unchanged error class.

## Replay

Run from the directory containing these scripts, using CPython 3.12.16 on Linux, reportlab 4.4.10 with its packaged Vera fonts, PyMuPDF 1.26.6 and blake3 1.0.12. All work directories must be fresh and private.

```sh
python -B create.py "$PRIVATE/corpus"
python -B verify.py "$PRIVATE/corpus"
python -B run.py --corpus "$PRIVATE/corpus" --work "$PRIVATE/experiment" \
  --pdfium "$PDFIUM" --arm previous="$PREVIOUS" --arm rootplus="$ROOTPLUS" --arm candidate="$CANDIDATE"
```

Omitting the corpus option regenerates the inputs in the work directory. The runner pins all executables and PDFium before starting. Each arm uses one parse worker, native PDF text, word references, plain output and retained furniture. Every parse receipt must report one successful fresh attempt, no warnings and zero OCR or structure pages. The runner checks source and layout hashes, word accounting and each records projection against the parse receipt. An error aborts the run. Publish the aggregate report.json and lock. Keep raw inputs, layouts and records private.

## Scope

The 20 base designs share code, vocabulary and styles. Eight correlated encodings per design stress geometric stability. Target counts support descriptive comparisons. They cannot support independent-sample confidence intervals or population claims. This suite covers clean vector pages and local deterministic records. Scans, OCR, multilingual text, general document formatting, public benchmark standings and real-world error rates require independent evidence. Elapsed parse time includes process startup in one fixed-order pass. Treat it as diagnostic.
