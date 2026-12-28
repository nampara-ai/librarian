# Exact signed quantities in structured tables

Frozen before running the parser. The unit of comparison is one claim linking a quantity to its row label and column heading. The two arms read identical records JSON. The ordinary records arm uses each figure's stored decimal, fixed scale of two, digit-bearing column, cell text, row label and complete column path. The experimental arm uses the separate observations export. This measures recovery of printed structured fields. PDF detection, OCR, arithmetic reconciliation and cross-page association are outside the test.

## Sampling and labels

Generate 72 synthetic tables in stable domain, stub and profile order. Cross four topics, two label styles and nine profiles. The paired numbered and plain variants share magnitudes. Eight entries in each schedule have four potential value columns. The five fixed-scale profiles use zero through four decimal places. The mixed profile includes comma grouping and an integer part above the IEEE binary64 exact integer limit. Other profiles contain interleaved account IDs, cohort years, malformed numeric fields or units, and a full table of non-quantities with a mix of text and numeric labels. Dates, statuses, blanks, category codes, labels, metadata and headers are all negative controls. Synthetic amounts are generated from integer mantissas before rendering signs. Parentheses, a minus glyph, ASCII minus, explicit plus, signed zero and trailing zeroes appear. The fixtures and scales are synthetic decisions.

The second group uses all 603 data rows and the seven installed CSV files named in SOURCES.json under /usr/share/freecad/Mod/CAM/Data/Threads. Each file becomes one HTML table. Preserve all source columns and strip outer field whitespace. The first column is the name, the third is a tolerance or class code. Every other data cell is a measured quantity. This group tests real engineering catalogue values in generated markup. The underlying CSV content provides ground truth for the printed strings. No assessment of the engineering validity of the supplied measurements is implied. The two groups are reported separately. Within each the denominator is the number of positive cells, so larger schedules have higher weight. Results describe the locked fixtures. Paired label variants, repeated patterns and related catalogues preclude interpreting cell counts as independent trials.

## Procedure

Use one HTML document with one table and one header row per case. File IDs q001 through q079 sort lexically. HTML paths, headings and labels use UTF-8. Generate sorted compact JSON with a terminal newline. INVENTORY.json gives the expected truth digest and counts. Each input digest is inside the locked truth. PINS.json fixes the command binary, PDFium, export script and ground truth. The parser receives only HTML files. Require first-attempt success, source and layout digest agreement, and zero duplicate or unassigned words. Save parse notes with the per-case metrics. Abort on failed integrity checks, schema mismatch or failing process. Freeze each records artifact by digest before applying either projection. Verifying these digests after export checks the read-only property.

## Metrics

Use zero-based row and column indices, first page, and the table's unique element ID. Every linked claim requires a nonempty row label and an attached nonempty heading path. Unlinked outputs count separately and earn no positive credit. Collapse whitespace in the label and path. Require the source row, column, first-column label coordinate, exact normalized label, one-element exact normalized heading path and an equal finite Decimal. This numeric metric treats differently printed scales and either sign of zero as equal. The strict metric additionally requires the exact displayed source text, exact ungrouped signed decimal string and original number of fractional digits. Parentheses and minus glyphs correspond to ASCII minus in the canonical string. Explicit plus is omitted. Signed zero remains signed. Apply no unit multiplier.

Credit a source cell once per metric. Every extra claim counts as a false positive. Every missed positive is a false negative. A mislinked or incorrect claim on a positive cell generally incurs both. Compute micro precision, recall and F1, with undefined ratios recorded as null. Perfect-table counts require full recall with no false positives and include completely negative tables. Report paired wins and losses, each scale, negative classes, and stub or profile groups. Include all cases. The plan fixes the scores, arms and sample ahead of execution. No outcomes inform changes to the test.

## Replay

Run the following from the script directory with Python 3.12, blake3 available, an empty scratch path and all pinned files. The generator uses the standard library. The evaluation uses blake3 to check parse digests.

    sha256sum -c LOCK.sha256
    python3 -B magnitude_cases.py /scratch/magnitude/cases --catalogue /usr/share/freecad/Mod/CAM/Data/Threads
    cp PINS.json /scratch/magnitude/cases/pins.json
    python3 -B magnitude_eval.py /scratch/magnitude/cases /scratch/magnitude/output ROOTPLUS PDFIUM OBSERVATION_SCRIPT

The output contains raw records and observations. Keep the raw material outside version control. The results JSON holds counts and digests. Use the pinned rootplus build and the exact script revision for a paired replay.
