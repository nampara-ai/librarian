# Native records and financial reconstruction

This study is isolated in the benchmark tools on the Finance branch. The [plan](PLAN.md) defines the development and transfer sets. The [earlier report](../forensics/README.md) documents the unmodified financial reader and its limitations.

## Pipeline

Use the native parser at [ab936c1](https://github.com/nampara-ai/librarian/commit/ab936c1e6c0fadc9775200d8b335730d73d53b3a) with plain Fast extraction, two jobs, furniture and word geometry. The deployment executable was built earlier on the same parser source. Each comparison shares one set of native layout receipts. The cross-study controls reuse the original native layouts. The peer is the default records command compiled from [1c561fb](https://github.com/nampara-ai/librarian/commit/1c561fb966a9f331f4e8a2ff8471216d0faa8fa7). It includes the independent year annotation change. Main [86d5a88](https://github.com/nampara-ai/librarian/commit/86d5a88d24704bfdb9b376d01370d8bf235bc52d) had the same Git tree, 490be6662df475263c851b116fa0f218797e5470, at verification. No publisher labels, benchmark IDs, page-specific offsets or truth files enter the reader. The records call receives the expected digest of each layout. The financial runner also checks original PDF hashes, page counts and word accounting. Record projections from other native parsers or platforms may differ.

The peer arm projects the native command's declared figures. The guarded arm runs the previous financial reader with complete and unique column paths required. The bridge arm consumes the peer's lower-level table membership, row labels and cell word IDs, including rows where the peer declined to declare a number. This experiment uses both readers on every document. There is no oracle selection. [Implementation](../../../tools/bench/forensic_bridge/bridge.py).

## Column evidence

[Geometry code](../../../tools/bench/forensic_bridge/geometry.py) requires at least two independent label rows supported by the native records. The physical line and the native record must agree on the label words and coverage of the printed words. It tests several sources of column evidence.

* A complete printed grid gives direct cell intervals. Header dividers identify spanning captions.
* In a table with underlined parent captions and a separate body separator, the horizontal extents establish the parents. Neighboring gaps estimate the ends of the parent fields. The algorithm groups leaf labels and estimates the field boundaries that make each printed label as close as possible to its cell center.
* For ordered annual periods, require distinct monotone years, native table support, repeated full vectors of numeric evidence and plausible heading alignment. The model uses empirical digit centers.
* A single native header tier can support a simple grid, a pair of matching horizontal endpoints or an open estimate. For open and annual estimates, a loose sign near an uncertain edge can suspend the row.

For a group of n labels, e means a cell edge and c means a printed center. With a fixed left endpoint, compute the next edge from twice the center minus the previous edge. If the final edge misses its independently estimated endpoint by d, add an alternating correction of magnitude i times d divided by n at edge i, choosing the final sign to close the gap. This is a least-squares fit of the center residuals subject to fixed endpoints. Width, center error and containment tests reject implausible fits. Unequal field widths are allowed. This model assumes centered labels. A page can violate that assumption. Estimated edges remain marked for review.

All numeric words, standalone punctuation, symbols and placeholders are partitioned before decoding the amount. The decoder refuses a glyph crossing a border, two numeric bodies in one interval, and a join across a surviving vertical rule. These rows retain native row numbers, edges and original word IDs. Arithmetic never supplies a missing value. Cross-page and accounting checks run on the integrated result. Any ambiguity about scale, currency, row prefix or sign remains material to a human reviewer.

[Hierarchy](../../../tools/bench/forensic_bridge/hierarchy.py) also accepts repeated child names on a common baseline when each higher caption has exactly one possible consecutive range of children. Horizontal reconstruction requires multiple native fragments with repeated shared physical rows. It finds the densest supported numeric lanes, partitions the headings and reconnects wrapped row labels under a proximity and indentation check. An open table can contain a one-child group. A native table fragment on its own is insufficient evidence for this operation.

[Annual schedules](../../../tools/bench/forensic_bridge/annual.py) require an explicit year-ended caption, monotone printed years, repeated occupied lanes, common whitespace boundaries and native membership. For an existing labeled table the narrow currency operation also requires the exact year word IDs and an already accepted value from the same source row in the same currency. Each added currency pair must have been explicitly held, with the same word IDs. Keep prior labels and scope. Preserve context disagreements as review flags. Where an earlier table has incomplete paths the wider candidate can replace it subject to covering all previous value words.

For a complete path, ordinary replacement requires a strict superset of the prior claims, using their source word IDs, printed value, format, normalized label and column path. The hierarchy exception requires the same signed source, row label and ordered header words, allowing a leading fragment to return to the context when the expanded context actually covers those words. A new scale blocks that replacement. Preserve the previous context when splitting grouped headings. Multiple overlapping tables block replacement. An [independent retention check](../../../tools/bench/forensic_bridge/retention.py) compares precise strings, ordered amount word IDs, page, path, signed value and format. It measures changes in prefix, title or unit separately. The independent publisher and authored-cell scorers measure accuracy.

[Calendar links](../../../tools/bench/forensic_bridge/periods.py) operate on the assembled tables. Consecutive printed month or quarter labels, consecutive year tokens and a matching physical center for each interval support filling a missing year reference. A conflicting cited year blocks the operation. [The mark check](../../../tools/bench/forensic_bridge/defense.py) searches adjacent baselines for unassigned marks within 0.75 font heights vertically and 1.8 horizontally. It holds the affected amount. It also suspends distant sign joins over two font heights with exceptions for bounded cells, fitted endpoints and paired parentheses. A sign owned by another cell on the same line can still belong to the wrong cell. These are conservative heuristics.

## Human review supplement

[Review code](../../../tools/bench/forensic_bridge/review.py) loads a verified base projection, runs the same native command and examines candidate figures without overlapping exported amount words. It requires a printed native heading source, word evidence for every header level and label, a noncolliding owner, an intact number with at most a separate currency prefix, agreement with the declared decimal, contiguous source words and the mark check. It carries through the original native review reasons. Explicitly held ambiguous sign operands remain unavailable. Native proposals can cover a table whose financial header was withheld.

The separate view includes base exports and new candidates. The immutable base retains every withheld table. Its hash and the count of withheld tables accompany the new view. The view clears the withheld copies to avoid double counting. The supplementary table carries a human review flag and has no assigned title or unit. Original arithmetic checks apply to base claims. No supplemental row participates in those checks. A printed period can still belong to another column. Strict reviewer verification of scope, units, scale, period and footnotes remains necessary.

## Replay

Use Python 3.12, Bash, blake3 and the dependencies in the appropriate source protocol. Prepare private inputs and set the shell variables for the source root, a new private directory, the native parser, PDFium library and peer executable. On Linux the study restricted the processes to logical CPUs zero through three. It used the CPU alone.

```sh
umask 077
B=tools/bench
python -B "$B/forensic_bridge/check.py"
python -B "$B/forensic_bridge/test_bridge.py"
python -B "$B/forensic_bridge/test_offsets.py"
python -B "$B/forensics/test_reader.py"
python -B "$B/forensics/test_arithmetic.py"
python -B "$B/forensics_banks/test_banks.py"
taskset -c 0-3 bash "$B/forensic_bridge/replay.sh" safety "$INPUT" "$NEW" "$PARSER" "$PDFIUM" "$RECORDS"
```

Choose the study in the command. The previous study names and input conventions are in the [prior instructions](../forensics/README.md). The additional panels are [counter](../../../tools/bench/forensic_counter/PROTOCOL.md), [issuers](../../../tools/bench/forensic_issuers/PROTOCOL.md), [external](../../../tools/bench/forensic_external/PROTOCOL.md) [holdout](../../../tools/bench/forensic_holdout/PROTOCOL.md), [future](../../../tools/bench/forensic_future/PROTOCOL.md), [period](../../../tools/bench/forensic_period/PROTOCOL.md), [final](../../../tools/bench/forensic_final/PROTOCOL.md) and [review](../../../tools/bench/forensic_review/PROTOCOL.md). Each uses a private prepared root with a pdfs subdirectory. The wrapper checks executable identities before and after the run. A completed run leaves complete.json. Keep source documents, answer keys, layouts, logs and individual reports private.

The Git object for the earlier reader is required to verify the [previous receipts](../../../tools/bench/forensics/verify_receipts.py) in this newer checkout. Fetch full branch history for that check. The new harness passes a callback into the financial projection before the original checking stage. The default callback remains the original extraction function.

The following commands take a fresh run of the final 13-company panel in NEW. The path RECORDS should have basename root-bin to reproduce the recorded input key. Repeat the same process for review, period or other publisher inputs using the matching scorer. Run review.py with the same Python sources used to produce the primary results.

```sh
D="$NEW/final"
taskset -c 0-3 python -B "$B/forensic_bridge/review.py" "$NEW/layouts" "$INPUT/pdfs" "$D" "$RECORDS" "$D/supplement" >"$D/queue.json"
python -B "$B/forensic_final/score.py" "$INPUT" --arm bridge "$NEW/layouts" "$D/bridge" --arm supplement "$NEW/layouts" "$D/supplement"
python -B "$B/forensic_final/fiscal_delta.py" "$INPUT" "$NEW/layouts" "$D"
```

For safety and counter, use paired_gains.py with study name, input root, layouts and study output directory. For the period study, run period_delta.py with input root, layouts, peer and bridge directories. For the post-extraction stability experiment, run invariance.py with layouts, source PDF directory and records executable. For independent parses, run repeat_check.py with first layouts, first projection root, second layouts and second projection root. Timing fields enter the layout digest. The check first validates each raw digest and then compares content after removing the timing field and its propagated digest.

The harness runs the Python readers and a separate native process for every file. The elapsed times in the receipts include all three projections, source checks, I/O and process creation after parsing. Several evaluations shared four eligible logical CPUs. Treat the times as observations under load. Deployment speed, memory limits and OCR quality need separate measurement.
