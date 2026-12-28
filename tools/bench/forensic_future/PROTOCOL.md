# Fiscal 2024 issuer transfer

Five public company filings supply native comparative cash flow statements
for fiscal years 2024, 2023 and 2022. The amounts are in millions. Each
reader receives one complete physical page per issuer. Freeze the arms
and source manifest before examining any predictions. Retain every page
and identify further use as regression testing after inspecting results.

| ID | Issuer and public PDF | PDF page | Eligible | Negative |
|---|---|---:|---:|---:|
| v000 | [Nike](https://s1.q4cdn.com/806093406/files/doc_financials/2024/ar/427857-1-_7_Nike-2024-Combo_Form-10-K_WR.pdf) | 63 | 93 | 42 |
| v001 | [Johnson & Johnson](https://s203.q4cdn.com/636242992/files/doc_financials/2024/q4/Form-10-K-2024-as-filed-13Feb2025.pdf) | 53 | 83 | 42 |
| v002 | [Procter & Gamble](https://www.sec.gov/Archives/edgar/data/80424/000119312524205698/d662202dars.pdf) | 51 | 94 | 45 |
| v003 | [Caterpillar](https://s25.q4cdn.com/358376879/files/doc_financials/2024/q4/d10913c3-95ae-450c-9432-f55a05fa18c0.pdf) | 65 | 109 | 61 |
| v004 | [FedEx](https://s21.q4cdn.com/665674268/files/doc_financials/2024/q4/8b5589de-a765-4fc7-b41b-162ef233ee5e.pdf) | 83 | 78 | 39 |

## Reference

The preparer selected accessible reports with three distinct annual
columns on one printed page, including the first cash flow page of
Johnson & Johnson's longer statement. Selection used public source
material only. The sample represents five issuers using related U.S.
reporting conventions. The estimates have limited transfer to other
countries, scans and report formats. The claim of freshness applies to
these particular inputs within the screened sets.

The [manifest](inputs.json) contains source URLs, archive SHA-256s,
column cuts, vertical intervals, four manually identified wrapped
labels and a fingerprint over the complete reference. BLAKE3 binds each
single-page input. The preparer selected the page from the original
filing and checked identical pixel output with MuPDF before and after
selection. MuPDF logged missing object warnings during preparation.
Repeating selection reproduced every single-page PDF and reference
byte for byte. The generated pages and raw sources stay private.

The [original reference helper](../forensic_issuers/prepare.py) checks
each complete row, account and all three signed values in document order
against Poppler's separate transcription. The additional joins in
[prepare.py](prepare.py) require both engines to reproduce each line
of the wrapped label. The three zero-based indices for a join identify
the target monetary row, MuPDF line and nonempty Poppler line. A
shared defect in the PDF text layer can affect both readers. This is
a comparison to printed statements, with no independent audit of the
underlying accounting.

The 167 rows include 480 printed amounts. Repeated normalized labels
exclude 23 amounts. The endpoint has 457 unique signed values, 229
negative, and monitors 20 dash slots independently. Use the exact same
[scorer](../forensic_issuers/score.py) and [definitions](../forensic_issuers/PROTOCOL.md).
A match requires a unique assignment by source page, normalized full
account, year and signed decimal. The stricter exact_supported measure
also requires non-reused numeric evidence that reconstructs the amount
inside its original rectangle. Report omissions, duplicate claims,
outside assignments, physical sign reversals and unlocated figures.
The scorer fingerprint in each result identifies the imported
implementation. SOURCE.sha256 also locks this panel's local wrapper.

The [benchmark overlap screen](overlap.json) includes 200 DP-Bench
and 1,010 ParseBench PDFs. The [additional comparison](history.json)
covers the prior issuer and external tests, Armenian bank report,
Treasury, Canada and Federal Reserve inputs, 102 files or 112 pages.
No exact file, page token multiset or grayscale image matches appeared.
Altered derivatives and related forms may evade this test.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, blake3 1.0.12, Poppler 25.03 and curl.
Use private, fresh directories. Supply files in WORK/raw or download from
the pinned URLs. The verifier reconstructs ideal source evidence, then
introduces sign flips, duplicate rows and ambiguous years.

```sh
umask 077
F=tools/bench/forensic_future
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B tools/bench/forensic_issuers/overlap.py "$WORK" "$DP" "$PARSEBENCH"
python -B "$F/history.py" "$WORK" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Provide directories of comparison PDF files to history.py. Project
each arm independently on the same layouts and retain only aggregate
measurements in version control.

```sh
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
