# Accounting signs and separators

See [physical cells and sign ownership](ownership/README.md) for the later opt-in cell audit, its independent trials and corrected sign labels. The numbers below describe the earlier amount reader.

**Use for review. Keep automatic financial corrections disabled.** The last independent public test returned 38 exact proposed spellings on 58 altered amounts. It withheld 20, including all eleven amounts with widely separated minus signs. A stress test transferred a minus from the next cell. Every number here measures a visible spelling in a specified rectangle. Posting a signed value to a row, period and ledger requires independent evidence for that assignment.

```sh
librarian --library "$LIB" audit-digits report.pdf --amounts --page 1 --pdfium "$PDFIUM"
```

[The reader](../../../crates/librarian-native/src/parse/witness/amounts.rs) inspects native PDFium glyphs and a locally rendered image. It compares the shape and position of dots, descending commas, flat strokes, crosses and opposing arcs to the baseline and median height of neighboring digits. It rejects malformed groups, unmatched parentheses and runs with unexplained neighboring marks. Output includes the original character run, a proposed spelling and the locations of each disagreement. The default trusts native digit identities. With --shifted or --private-use it also consumes suggestions from the [digit audit](../digit-audit/README.md). Neither path supplies a decimal scale, currency conversion, missing sign or accounting interpretation. A lone dash has no digit anchor. An empty result cannot certify an amount.

## Transfer history

The collectors chose and checked the PDFs independently of the checker. New public publishers contributed actual financial pages with visible reference cells. Each treatment changes a PDF character map while keeping the rendered page identical to its paired control in both MuPDF and Poppler. Real documents and synthetic faults answer a narrow question about controlled recovery. Natural fault rates remain unknown. Generated pages vary type, layout and spacing. Their repeated variants share the same 100 authored positions per wave. Treat within-page and within-design results as correlated.

| First exposure | Public exact | Unsafe | Empty | Generated ordinary exact | Generated shifted exact |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Initial reader](RESULTS.md) at 0fae55b | 82/96 | 0 | 14 | 337/523 | 400/523 |
| [Boundary check](second/RESULTS.md) at 2a1b7c7 | 66/73 | 4 | 3 | 235/544 | 265/544 |
| [Detached-sign check](final/third/scores.json) at 6b53850 | 38/58 | 0 | 20 | 98/559 | 116/559 |

The three tests vary in difficulty. They cannot measure a gain between versions. Replays give that comparison on exposed data. The first six public pages went from 82 to 96 to 88 exact readings. The next five went from 66 exact with four unsafe fragments to 63 exact with none. The newest checker gives up correct readings to withhold uncertain ones. Counts include empty and failed cells. A match requires one whole suggestion and agreement with both the authored source spelling and the printed target, retaining every mark. Details are in the [first](PLAN.md), [second](second/PLAN.md) and [third](third/PLAN.md) protocols.

## Final independent check

Four new Italian reports contributed 58 amounts with separators. One shares a reporting format with a previous source. The checker recovered 15/15, 10/15, 5/12 and 8/16 by page. It recovered both parenthesized totals, two of six compact leading negatives and zero of eleven negatives separated by 20 to 50 points. The two parenthesized values share a spelling. Of the 18 cells containing both period and comma, all with the comma last, ten were exact. It recovered 34 of 39 unsigned amounts. All 58 intact controls were quiet. The 126 other proposals on the altered pages have no labels. [Source inventory and method](third/public/README.md).

The final [paired-column challenge](third/synthetic/README.md) has 559 changed and 141 intact placements. Ordinary mode yielded 98 exact, 455 empty and six unsafe readings on damaged cells, plus one alert on an intact neighbor. Shifted mode yielded 116 exact, 436 empty, seven unsafe and the same intact-cell alert. No clean page was flagged. An intact cell on an altered page still carries risk.

Two source placements account for every bad suggestion across these variants. In the trade layout at target 10, the next number's leading minus became a trailing minus on the previous amount. Printed `1,595.44` and `-3,747` produced a suggestion for `1,595.44-`. In the seed layout at target 17, the reader dropped the explicit plus on `+2.909,99`. Target indexes start at zero. Several signed pairs deliberately place a sign closer to its neighbor than to its own digits. The correct action when ownership is ambiguous is to withhold the amount.

## Geometry experiment after inspecting the failures

[The diagnostic](bounds.py) uses three alternatives. The first borrows reference cell rectangles. It rejects a proposal extending outside the cell or leaving visible marks in the side margins. The other two use the actual Fast layout. Each requires one table cell owning the proposal center and exact raw text agreement. The strict test also checks the entire box and side margins. The looser test checks changed glyph centers. Each alternative sees the same proposals. These are retrospective diagnostics. No filter feeds the measurements above.

| Region source and test | Correct public kept of 38 | Correct generated kept of 98 | Unsafe generated kept of 7 |
| --- | ---: | ---: | ---: |
| [Known rectangles with margin checks](final/third/bounds.json) | 36 | 98 | 0 |
| [Fast cell with strict containment](final/third/automatic.json) | 5 | 0 | 0 |
| [Fast cell with changed centers](final/third/centers.json) | 13 | 61 | 0 |

The reference rectangles supply privileged information. Fast returns word bounds that can clip printed strokes or span multiple amounts. On the final public sheet group, 25 of the 38 exact proposals failed raw equality with the assigned Fast cell. On the earlier [spacing experiment](second/results/centers.json), the looser check admitted 16 unsafe generated suggestions. Each method remains unsuitable for automatic corrections.

**Integration recommendation for Root and Brunel.** Carry physical cell boundaries, word membership and adjacent empty space through reconstruction. Require a unique owner for each sign, including when a sign occupies its own column. Leave ambiguous assignments open and show both adjacent source cells together. Repeat the test on a fresh layout family, scoring the full row, period and printed amount together. Keep the first-pass results from each exposed panel in the regression suite.

## Additional checks

* [Final untouched control replay](final/control_coverage.json) covers 12 whole reports and 277 pages. There were zero alerts, 3,132 readable runs among 5,600 candidates and 180 pages with a readable run. Rotation skipped 26 pages. These pages lack exhaustive visual labels.
* [Older natural failures](final/development.json) yielded 46/56 and 21/42 whole proposed spellings with shifted digits, and 24/28 on a credit-union report with private-use digits. These are development counts with proposal-only labels.
* [Baseline comparison](final/parser.json) found no Markdown, word, layout, font or outline changes on the 135 paired and generated PDFs. All 73 native unit tests and four Python scoring tests passed. The focused Rust lint and format checks passed. Single-page, invalid-page, incompatible-mode and legacy digit-command checks passed.
* [Replay instructions, hashes and evidence format](RUN.md). Retain the seven unsafe ordinary-mode placements and the additional shifted-mode failure in the failure count. Measure newly drawn layouts separately from these examples.
