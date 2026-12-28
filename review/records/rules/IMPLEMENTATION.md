# Engineering notes

## Recover lines before reconstructing a table

A single PDF fill operation can contain several disconnected rectangles. One example is a vertical edge per column plus one small square at a corner. Before this change the fast path classified a tall, wide batch by its outer box. The lattice received the individually painted dividers and lost the ones inside the batch. In a nested header that can collapse several titles onto one parent, or leave two adjacent blocks with the same printed leaf labels indistinguishable.

[The native reader](../../../crates/librarian-native/src/parse/bars.rs) consumes each contour in display coordinates during the existing segment walk. Every part has to close as an axis-aligned rectangle. Lines use the same maximum thickness and minimum length as single bars. Each batch needs at least two lines. Small joints are permitted. Overlap under even-odd fill or opposing winding aborts the batch. Rules enter the page atomically after validation. The existing 400-segment limit bounds each batch to 100 rectangles. An append that would take the rule list above 4,000 fails. Later ordinary strokes may take it above that limit. Lattice reconstruction skips grids above 4,000 merged strokes. The effect on dense drawings remains unmeasured. Studio retains the original bounding box as a coverage candidate. The separate overpaint pass still runs before this interpretation.

## Reconstruct joints and merged headings

[Lattice reconstruction](../../../crates/librarian-core/src/layout/lattice.rs) collects the ends of the vertical segments in addition to the horizontal lines. Many short endpoints above and below a rule can shift the mean of the first cluster far enough for a second cluster to form. Both candidates can then claim the same printed horizontal bar. This creates a narrow extra row and can destroy a multi-column header.

The first repair accepted a single physical line inside the interval with each proposed edge within the existing snap tolerance. The guarded version also requires both neighboring row edges to have printed horizontal support. This keeps a header bar above a vertically segmented body from changing which structure wins the table comparison. It preserves ambiguous joints near competing lines and refuses to collapse a row containing a word center. A word clearly spanning the interval outside the inked horizontal extent is compatible with a partial divider. This matters for a vertically centered row label beside a two-level header.

[Header repair](../../../crates/librarian-core/src/layout/tables/grouped.rs) runs after settling which rows contain data. The label above the empty cell must occupy the same column. A neighboring printed group must contain two textual leaf cells, which may have equal names. The bottom of a painted box for the label must agree with the fill under the neighboring leaf, and a drawn separator across the label vetoes the merge. A successful match removes one empty cell and extends the label box. It moves no source words. The final table text is assembled after the structural decisions.

## Wrapped descriptions

[Description recovery](../../../crates/librarian-core/src/layout/tables/descriptions.rs) operates on native, unruled, unspanned grids. A label-only continuation needs a price row on each side, a full preceding line, consistent spacing and style, and sentence evidence. A final two-line qualifier outside the initial grid needs independent support from a prior wrap, an emphasized label, a conjunction and a repeated phrase. Combining rows preserves the original price tokens. The checks reject detached markers, competing separators and unsupported numeric fragments. English clause cues and an exception for a four-digit citation ending a parenthesis limit this heuristic. A plausible-looking continuation can still be an independent label. Keep the originating page available to a reviewer.

## Integration boundary

The experiment includes Root's held-word and raised-note changes through 9c409af. Root's 9c409af tree matches main at a95de6b. The combined baseline also includes the prior ledger integration. The prior integration supplies both Claude branches' earlier selected changes. Tesla's newer competing-reading work at ac17a93 motivated checking the evidence behind alternate structures. Comparing word counts alone cannot distinguish two parent labels or verify the owner of a signed amount. The code here tests the geometry, ownership and competing signals directly. The newer model-selection policy and the separate Studio interface at 37bee72 remain independent.

The [measurement experiment](OBSERVATIONS.md) is a Python research tool. It consumes ordinary records reports. Monetary figures, measurement observations and review holds keep separate identities. Model assets, production dependencies, command-line options and the shipped output schema are unchanged by the parser experiment.
