# Can a near-full rotation hide native digits?

The 360-degree finding on u405 motivated this check. Before running either reader I selected the first three qualifying new publisher hosts from cached public financial-report candidates. The selection rule inspected up to five previously ranked table pages per report. A page needed at least five ones or sevens with PDFium character angles within one degree of a full turn. All qualifying pages from those hosts entered selection.json. The candidates had undergone document discovery and table screening. The three source hosts and digests did not occur in the earlier Kepler review inventory. Freshness applies to this reader test.

The paired test uses the reserve CMap editor. For simple fonts without an explicit ToUnicode map it supplies destinations for 1 and 7. All target digits exchange destinations. The answer key uses the original PDFium decimal character and index. Verification requires unchanged PDF objects outside those mappings, exact 144 dpi RGB agreement from source page through isolated page to altered page, equal target counts against MuPDF text traces, a changed character at every 1 or 7 index and identical text everywhere else. A preliminary page insertion changed a render on 628. Page selection retained the full source render. The truth file was written before either predictor ran.

This diagnostic uses native audit mode with the same PDFium library. Gated is the width check from PR 136. Turn adds near-full-turn acceptance to standalone native audit. The initial measurements call the Rust witness::audit function directly. Intact controls count every proposal. On the altered copy, outside lists proposals away from a swapped digit and wrong lists proposals with a value differing from the original source character. Missing counts include every abstention. The test measures resilience to controlled mapping errors. Individual digits share maps and the source character may itself be wrong.

## Replay

Place each original publisher PDF under the corresponding selection.json key in INPUT, such as 412.pdf. The script verifies the source hashes. Set RESERVE to review/transfer-20261227/amount-audit/ownership/columns/grid/reserve. Set OUT to a scratch directory, PDFIUM to the local library file, and LIB to a Librarian library directory for complete CLI builds. Use PyMuPDF 1.26.6 and Pillow. Leave LIB unset to run dedicated single-path harnesses. Leave MODE unset for standalone native reading.

```sh
python -B near.py "$RESERVE" "$OUT" "$INPUT" gated="$GATED" turn="$TURN"
cmp truth.json "$OUT/truth.json"
cmp gated.json "$OUT/gated.json"
cmp turn.json "$OUT/turn.json"
```

## Results

The six intact pages generated zero flags with either reader. Across 416 swapped digits, gated recovered 57 and turn recovered 396. All 57 earlier recoveries held. The 339 additional recoveries occurred among 342 positions showing a near-full angle. Both readers returned zero wrong proposals and zero flags outside the swapped indices. Turn withheld 20 positions, including indices 1622 on 632 page 30 and 1666 and 1684 on 632 page 40 at near-full angles.

By publisher, 412 moved from 30 to 59 of 64, 628 moved from 11 to 209 of 218, and 632 moved from 16 to 128 of 134. This sample intentionally concentrates the angle condition. It estimates recovery for these controlled substitutions. It provides no estimate of how often the condition occurs in arbitrary documents.
