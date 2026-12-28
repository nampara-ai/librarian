# Detached negative signs and embedded dollar amounts

The [manifest](inputs.json) fixes three annual statements, source pages, physical column bands, signed amounts, row labels and two paired issuer controls. Selection used publisher PDF geometry. Grading remained separate. The reports were previously available for screening in the [first](../instance_dots9/acquisition.json) and [second](../instance_dotrep9/acquisition.json) dot archives at entries 41 and 39 respectively. This is a targeted test on two previously ungraded families drawn from those archives.

| Key | Reporting entity | PDF page | Years in print order | Unit |
| --- | --- | ---: | --- | --- |
| t0 | Dominion Energy, Inc. | 73 | 2025, 2024, 2023 | millions |
| t1 | Virginia Electric and Power Company | 81 | 2025, 2024, 2023 | millions |
| t2 | Sila Realty Trust, Inc. | 63 | 2024, 2023, 2022 | thousands |

The first two statements come from one combined filing. Each negative amount in both statements has a detached closing parenthesis in PyMuPDF words. There are 62 such cases in t0 and 49 in t1. A distributions row specific to Dominion and an affiliated receivables row specific to Virginia Electric serve as separate present and absent controls in both directions. The shared filing has common labels and amounts. The test indexes each full page independently.

Sila has 43 negative amounts with joined signs. Its supplemental interest description contains three dollar amounts in the same line as the actual payment amounts. The caption contains 0, 0 and 44. The payment cells hold 18,335, 21,671 and 17,361. Tests of wrapped disclosure labels require separate examples. References include five supplemental rows and both other statements through ending cash.

[Preparation](prepare.py) uses the prior [dual-reader and raster checks](../instance_receipts10/PROTOCOL.md). [Verification](verify.py) confirms issuer, year bands, units, detached closing signs, unambiguous row anchors and the supplemental caption. All 27 section subtotals, nine net movements, nine closing identities and six interyear carry checks reconcile exactly. These arithmetic checks cover the primary statements. Supplemental figures rely on source evidence. The 125 rows hold 334 signed values and 41 dash positions. Dashes retain their distinct state.

The [overlap screen](overlap.json) used cached prior signatures and supplemental PDF sets. Across 23 prior manifests it found zero matches for publisher IDs, source URLs and original hashes. An alias scan covered Dominion Energy, Dominion Resources, Virginia Electric, Sila Realty and Carter Validus in prior inputs.json files. Across 269 finance files, 200 DP files and 1,010 ParseBench files, it found zero exact matches on file hashes, normalized page tokens and grayscale thumbnails. The checks leave near-duplicate language, page templates and unlisted related issuers possible. The two families represent targeted failure modes.

Run from the repository root with Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler. Use a private, fresh WORK directory. Grade the original run and all subsequent replays separately. The [lookup launcher](lookup.py) reads one native layout and one checked index per page. Repeat the [initial overlap command](../instance_receipts10/PROTOCOL.md) with this directory as F and append the receipts10 and receiptconfirm PDF slice directories to the list of earlier files.

```sh
set -eu
umask 077
F=tools/bench/instance_receiptlast
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/lookup.py" --root "$WORK" --layouts "$LAYOUTS" --indices "$INDICES"
```
