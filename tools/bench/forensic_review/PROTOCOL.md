# Supplemental blind cash flow review

Freeze the review policy and all comparison arms before reading results.
The reference preparer used public fiscal 2025 reports and had no access
to predictions on this panel. Five download attempts yielded four PDFs.
One exceeded 12.5 MB and the Procter & Gamble report duplicated an issuer
from the prior studies. Retain all three new issuers and count any failure
as such. Each selected page covers 2025, 2024 and 2023, in millions.

| ID | Issuer | PDF page | Signed entries | Eligible | Eligible negative |
|---|---|---:|---:|---:|---:|
| q000 | Delta Air Lines | 61 | 92 | 83 | 35 |
| q001 | CF Industries Holdings | 84 | 104 | 100 | 47 |
| q002 | W.W. Grainger | 51 | 102 | 96 | 41 |
| All | | | 298 | 279 | 123 |

The [source manifest](inputs.json) pins URLs, file digests, reference
boundaries and the private answer fingerprint. The [prior transcription
procedure](../forensic_final/PROTOCOL.md) runs unchanged. Each selected
row must agree across PyMuPDF and Poppler on printed account, ordered
signed amounts and dashes. Each extracted page must retain identical
transcription and boxes, plus identical Poppler grayscale pixels at
72 dpi. Two preparations produced identical PDFs and keys. The engines
share the source text layer and may share errors.

Use the [issuer scoring rules](../forensic_issuers/PROTOCOL.md) unchanged.
The 110 monetary rows include 298 amounts and 32 dashes. Repeated
normalized account names exclude 19 amounts and two dashes. Report exact
supported assignments out of 279, wrong, missing, multiple, polarity and
physical evidence errors. Track 30 unique dash positions and all outside
claims separately. The verifier exercises mock reference records and
deliberate corruptions. Its counts describe the scoring self-test.

[Overlap screening](overlap.json) found zero file, normalized word
multiset or grayscale thumbnail matches against 200 DP-Bench, 1,010
ParseBench and 120 prior financial study inputs. This convenience sample
covers three comparative corporate cash flow pages. Issuers can share
templates. Results support limited claims about transfer to these pages.

## Replay

Follow the [prior setup and parser commands](../forensic_final/PROTOCOL.md)
with a new private WORK directory and this panel path. FINAL_PDFS contains
the thirteen previous cash flow pages. Retain PDFs, labels and individual
records privately. Project each arm against the same parsed layouts.

```sh
umask 077
F=tools/bench/forensic_review
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" "$FINAL_PDFS"
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
