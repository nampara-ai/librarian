# Paired sign ownership controls

This synthetic screen was constructed from the K-02 brief and example fixtures. The author saw the earlier failure descriptions. Candidate code and predictions were sealed during construction. All monetary and quantity strings, mark positions and slots were assigned by the generator. The resulting labels test specific ambiguities. The fixtures share designs and provide no population estimate.

## Evidence

The 22 single-page PDFs contain 346 determinate numeric positions. They cover 44 genuine negatives, 36 positive amounts next to unavailable fields, 176 plain numbers and 90 numbers on other rows. Each of the 36 placeholder dashes has its own address. Eight additional marked strings have ambiguous polarity.

Each pair p01 through p10 has identical horizontal stripes through its body rows at 216 dpi in PDFium. The reader must use evidence beyond those stripes to resolve the 36 paired positions where the polarity changes. Four disputed positions per pair change polarity in p01 through p06 and p09 through p10. Two change in each of p07 and p08. The other two in each of those mixed pairs require a minus on both sheets.

* p01 and p02 place occupied columns below the disputed rows. Their headings either repeat the original columns or introduce a separate inventory. The gaps measure 2.85 and 7.25 em.
* p03 and p04 place those numbers above the disputed rows. A horizontal stroke occurs on both sheets of each pair.
* p05 and p06 use a section caption without repeated column names.
* p07 and p08 mix a dash placeholder and a genuine minus on the same line. Relevant numeric evidence occurs under one of the two marks.
* p09 has informative headings and a legend. It has no counterexample in another row.
* p10 has one group caption. Only the legend changes between the two PDFs. This deliberately challenges any reader limited to the geometry of the table.
* p11 and p12 omit both column headings and the legend. The eight ambiguous positions are recorded as held or exposed. No polarity is asserted there.

The font faces are Courier, Times Bold, Helvetica Oblique, Courier Bold and Times Bold Italic. Coordinates are in displayed points with origin at top left. Each truth record includes the physical box and PDFium indices of every digit group and mark. The generator checks the PDFium text and disjoint physical membership. A second run reproduced the PDFs and truth byte for byte. Page renders were inspected, including the legend pair in Poppler.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, pypdfium2 5.13.0 with PDFium 153.0.7999.0 and Pillow. Set WORK to a new scratch directory. Run in the directory with make.py, grade.py, truth.json and SHA256SUMS.

```sh
sha256sum -c SHA256SUMS
python -B make.py "$WORK"
cmp truth.json "$WORK/truth.json"
python -B grade.py "$WORK" "$BEFORE_JSON" "$AFTER_JSON" "$RESULTS"
```

Collect JSON before the last step. Supply one directory per build, with one result per PDF keyed by file stem, such as p01a.json. Run each PDF through audit-digits with --amounts --cells and the same PDFium library. Choose a fresh RESULTS directory. Keep source labels frozen before looking at results.

The grader includes findings and unchanged claims. An exact field needs a single complete body with the correct source indices, sign identity, spelling and unchanged source. A separate count records every placeholder consumed by any claim. A cross-field claim can affect multiple targets. The outside count covers claims touching no labeled body. The summary lists joint outcomes in positive/negative order for the 36 polarity reversals. Each phase also records every target outcome, exposed spellings and ownership reasons. A smoke test using constructed claims confirmed all 346 exact results with correct membership and detected 36 false signs, 44 lost signs, 176 partial bodies, 90 omissions and eight exposed ambiguities after mutations.
