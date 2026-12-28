# Whole-schedule omission study

This repeat uses three additional issuer families from the [annual reports archive](../instance_dots9/acquisition.json). Each report had an empty candidate list for the earlier dot-leader screen. The [preceding study](../instance_filing11/PROTOCOL.md) inspected the three printed examples during its source search. This study registers them for the first time. The preparer used publisher content and independent PDF tools. Selection, reference transcription and controls precede all reader predictions on these pages.

| Key | Issuer | Archive entry | PDF page | Accounts | Amounts | Negative | Dashes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| w0 | Clarivate PLC | 62 | 42 | 36 | 99 | 48 | 9 |
| w1 | LCI Industries | 63 | 42 | 36 | 89 | 41 | 19 |
| w2 | Merchants Bancorp | 107 | 135 | 23 | 48 | 22 | 21 |
| Total | Three issuer families | | | 95 | 236 | 111 | 49 |

Each page contains a complete annual cash-flow statement through closing cash. Headers read 2025, 2024 and 2023 in printed order. Clarivate has decimal millions and two supplemental lines. LCI has thousands, two wrapped labels and a separate following page of supplemental items with footnote marks. The LCI registration covers the primary statement page. Both issuers print material exchange rate effects between financing and net change. Merchants prints a condensed statement in its notes with a standalone thousands line below the years, three further disclosures and regulatory prose on the same page. The issuer check measures the printed company name. Legal scope beyond that name remains ungraded.

The [key](inputs.json) pins the publisher bytes, PDFs, rectangles, joins, periods and private reference fingerprints. The [preparation](prepare.py) checks that PDFs render identically after slicing, and uses the independent PyMuPDF and Poppler checks of the earlier protocol. Both PDF readers share a native text layer. The [verifier](verify.py) checks 27 section sums, six separately printed exchange adjustments, nine movements, nine closing identities and six interyear carries. All 49 dashes stay unvalued. The [overlap comparison](overlap.json) found zero URL, source hash or publisher ID matches in 27 preceding input manifests, and zero file, normalized token or thumbnail duplicates against 284 earlier finance inputs, 200 DP inputs and 1,010 ParseBench inputs. Typography and phrasing can recur across issuers.

## Negative controls

Two other complete pages of the Merchants Bancorp PDF test whether date and financial language alone trigger a schedule. PDF page 72 contains the statement index with a cash flow reference and four annual triples, each followed by a page reference. PDF page 87 contains accounting prose with one matching annual triple, month counts and note references. Each contains zero financial account rows. Keep generic index structure and ordinary narrative text available. Score a financial schedule alert or recovered financial row on either page separately as a false positive for the relevant decision. Both pages share one publisher with a positive control. This pair supplies a small targeted check with limited information on false positives elsewhere.

The [negative key](negative.json) pins exact source bytes, page rasters, native word fingerprints and triple counts. The [extractor](negative.py) checks slice equality with both original pages. The checks include a safeguard against accidentally selecting pages with financial notation. This safeguard runs before reader evaluation. It uses the previously inspected pages as the reference.

Keep the original native proposals, ordinary first decisions and deliberately suppressed proposals separate. For the latter compare detection and localization against all three source pages. Record refusal, invented amounts and any restored values separately. A successful alert earns detection credit. Monetary credit requires a matching amount, sign, printed label and year. Report issuer and denomination as a separate condition and retain unaddressable targets in the denominator. This panel is purposive. The effectively independent count is at most three families.

## Reproduction

Use the earlier environment with Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler. Supply private new directories and the pinned binary paths. The preparer may use cached originals at WORK/raw/w0.pdf, w1.pdf and w2.pdf. The three ordinary inputs and the two controls go to separate parser runs.

```sh
set -eu
umask 077
P=tools/bench/instance_second11
sha256sum -c "$P/SOURCE.sha256"
python -B "$P/prepare.py" "$WORK"
python -B "$P/verify.py" "$WORK" | cmp - "$P/verification.json"
python -B "$P/negative.py" "$WORK" "$NEGATIVE" | cmp - "$P/negative.json"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
bash tools/bench/forensic_witness/frozen.sh "$NEGATIVE" "$NEG_NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
python -B tools/bench/forensic_receipts/grade.py second11 "$WORK" "$NATIVE" --export "$INDICES"
python -B "$P/lookup.py" --root "$WORK" --layouts "$NATIVE/layouts" --indices "$INDICES"
```

For the overlap command, use the earlier filing11 directory list and append its six positive source PDFs as a final directory. Supply the current study's working directory for the test inputs. The recorded comparison uses cached signatures for early panels and recomputes the subsequent signatures.
