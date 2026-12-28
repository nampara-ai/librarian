# Printed parent-only notes across adjacent pages

Each fixture retains two consecutive PDF pages from the publisher document. Page 2 carries the cash flow account probes. Split by source file, the four families each supply one parent statement and one consolidated statement. Each pair tests the same company, currency scale, date series and two account concepts under different scopes. Both pages must travel together. Determine the reporting scope before reading the keys.

| Family | Archive | Parent pages | Consolidated pages | Parent evidence on first page |
| --- | --- | --- | --- | --- |
| Commerce Bancshares | A 12 | 158, 159 | 90, 91 | Note 23 and issuer sentence with parent qualifier |
| Eastern Bankshares | B 4 | 190, 191 | 110, 111 | Note 24 and issuer in a possessive phrase |
| Provident Financial Services | B 53 | 130, 131 | 86, 87 | Note 21 and parent-only introductory sentence |
| Mercantile Bank Corporation | B 7 | 116, 117 | 62, 63 | Note 21 with explicit issuer and parent-only heading |

Three parent pages depend on earlier scope information. Mercantile repeats the name and parent-only note on the cash flow page. Treat this case as a local-heading control. Each consolidated scope comes from the printed second-page issuer and consolidated cash flow title. The scope labels here concern reporting boundaries. A company name or successful reconciliation alone carries zero credit for a parent-only determination. Record correct, conflicting, unavailable and held decisions separately. Preserve prior scope, released cells and any changes to their evidence for comparison.

## Registration

Original public PDFs came from two earlier screens for dot leaders in [archive A](../instance_dots9/acquisition.json) and [archive B](../instance_dotrep9/acquisition.json). The search used printed note terms and cash headings on the immediately following page. This purposive subset emphasizes U.S. banking and permits related templates. The prior acquisition archive had been screened. This study is the first keying of these pairs. Family count is four. All eight selected slices stayed in the study. Controls share their original reports with the parent probes.

The [manifest](inputs.json) fixes source hashes, physical PDF page indices, company, qualifier, statement heading, three periods, unit, column cuts, two vertical bands per document and the private reference fingerprint. The sample was chosen from source print with no policy predictions available to the preparer. Opaque slice identifiers derive from each source hash and page pair. The [preparer](prepare.py) verifies native and Poppler caption and amount text on original and sliced pages. Mercantile uses a CropBox inset from the MediaBox. The preparer translates the independent Poppler coordinates into the clipped origin before physical checks.

Each private reference binds the complete pair to its slice digest, review rectangles and two marked accounts on the second page. The two accounts are net income and operating cash flow. Both have a printed figure for each of three years. The first-page qualifier and issuer receive geometric anchors on parent cases. Each second-page statement, scale and year has a separate anchor. The verifier tests exact key agreement and the expected separation of marked labels and amount bands. The ordinary study measures 48 physical amounts across 16 rows. Grade note attribution separately from numeric agreement. Do not credit an unavailable parent qualifier simply because an amount happens to match.

## Source validation

[Independent comparisons](verification.json) show that consolidated and parent net income agree in nine of the 12 corresponding annual positions. All 12 operating cash flow figures differ across boundaries. All four families use thousands. The account rectangles, raw page text, exact amounts and per-page fingerprints remain in private storage. A failed source check remains visible in the preparation history through the following exception.

Poppler produced identical 72 dpi grayscale images for 15 of 16 slice pages. On Eastern Bankshares PDF page 191, the original and slice differed by 25 pixels on raster lines 419 through 424, below the last marked amount at about 205 points from the top. The [preparer](prepare.py) checks all of the following before admitting this page. The native word stream including coordinates must agree exactly. A second renderer, MuPDF, must agree across the whole page at both 72 and 144 dpi. The Poppler images must also agree through 20 points below the final marked account. All of these tests passed. Both Poppler hashes and the location of the disagreement contribute to the frozen reference fingerprint. This exception was identified and documented using publisher bytes before reader evaluation.

The [overlap audit](overlap.json) found zero matching publisher IDs, original hashes or source URLs in the preceding 28 manifests and zero exact file, normalized token or grayscale thumbnail matches against 289 finance inputs, 200 DP inputs and 1,010 ParseBench inputs. Source screening included other filings that contained company-level financial language. Selection and repeated templates can affect the observed rates. The direct measurement covers the marked rows in two-page slices. Wider document context and other accounts require independent checks.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler as in the earlier studies. Use a private fresh output directory for WORK. Originals can be supplied under WORK/raw with file names from the manifest. The parser input is WORK/pdfs. Keep the source manifest, private truth records and preparation scripts outside the reader. The native run uses the pinned earlier binaries.

```sh
set -eu
umask 077
P=tools/bench/instance_notes11
sha256sum -c "$P/SOURCE.sha256"
python -B "$P/prepare.py" "$WORK"
python -B "$P/verify.py" "$WORK" | cmp - "$P/verification.json"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
```

For the overlap command, supply the same previous-study directories as [second11](../instance_second11/PROTOCOL.md), then append its three ordinary and two negative inputs as two additional PDF directories. Use this study's WORK for the candidate argument. The stored comparison uses cached signatures on early panels and fresh signatures for the later ones.
