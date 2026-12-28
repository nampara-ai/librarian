# Fiscal 2025 cash flow transfer

Freeze all arms before predictions. The preparer selected one whole
consolidated cash flow page per issuer from public fiscal 2025 filings,
independently of reader code and predictions. Each page compares 2025,
2024 and 2023. Some filings continue on later pages. Score only the
designated pages. Every report successfully retrieved in this acquisition
batch is represented. A separate Werner candidate exceeded the initial
11.5 MB download cap. Retain all thirteen study inputs, including failures.

| ID | Issuer and public report | Physical page | Eligible | Negative |
|---|---|---:|---:|---:|
| t000 | [CVS Health](https://s206.q4cdn.com/752775519/files/doc_financials/2025/q4/2025-Form-10-K.pdf) | 98 | 73 | 44 |
| t001 | [NIQ Global Intelligence](https://s206.q4cdn.com/369095886/files/doc_financials/2025/ar/NIQ-2025-Annual-Report.pdf) | 99 | 105 | 59 |
| t002 | [Starbucks](https://s203.q4cdn.com/326826266/files/doc_financials/2025/q4/SBUX-9-28-2025-10-K-FINAL.pdf) | 49 | 111 | 50 |
| t003 | [Illinois Tool Works](https://s204.q4cdn.com/218186261/files/doc_financials/2025/sr/Form-10-K.pdf) | 51 | 102 | 46 |
| t004 | [General Mills](https://s29.q4cdn.com/993087495/files/doc_financials/2025/ar/GIS009_10K_2025_Bookmarked.pdf) | 48 | 107 | 56 |
| t005 | [Whirlpool](https://s202.q4cdn.com/229739679/files/doc_financials/2025/ar/Whirlpool-2025-10K.pdf) | 57 | 94 | 36 |
| t006 | [Sherwin-Williams](https://s2.q4cdn.com/918177852/files/doc_financials/2025/ar/SHW_2025AR_FINAL_ADA.pdf) | 72 | 118 | 53 |
| t007 | [Phillips Edison & Company](https://s204.q4cdn.com/188135007/files/doc_financials/2025/q4/PECO-Q4-2025-10-K-Filed-Version.pdf) | 60 | 114 | 44 |
| t008 | [McKesson](https://s24.q4cdn.com/128197368/files/doc_financials/2025/q4/MCK_10-K_3-31-2025-FINAL-WITH-EXHIBITS.pdf) | 64 | 116 | 53 |
| t009 | [Visa](https://s29.q4cdn.com/385744025/files/doc_downloads/2025/Visa-Fiscal-2025-Annual-Report.pdf) | 80 | 106 | 46 |
| t010 | [Pfizer](https://s206.q4cdn.com/795948973/files/doc_financials/2025/q4/2025-Form-10-K.pdf) | 62 | 111 | 57 |
| t011 | [Oracle](https://s23.q4cdn.com/440135859/files/doc_downloads/proxy-voting-material/2025/09/Oracle-2025-10-K-PDF-Final-9-26-25.pdf) | 69 | 97 | 41 |
| t012 | [EnerSys](https://s206.q4cdn.com/482396552/files/doc_financials/2025/q4/Enersys-10-K-0001289308-25-000017.pdf) | 64 | 120 | 55 |

## Reference

The [manifest](inputs.json) pins original bytes, evaluation columns and
vertical intervals, four wrapped account labels and the complete truth
fingerprint. Each page is bound to its own BLAKE3 digest. The preparer
screened prior data for [overlaps](overlap.json). The 200 DP-Bench,
1,010 ParseBench and 107 previous finance files contained no matching
PDF bytes, normalized page token multiset or 96-pixel grayscale digest.
Issuer conventions and template families remain correlated. This is a
convenience sample of comparative statements.

PyMuPDF supplies words and coordinates. Poppler independently checks
every selected printed account, signed amount, currency marker, dash
and ordering after normalizing whitespace. The transcription groups
words within 3.5 points of the first word top to handle rows with dot
leaders. A complete MuPDF row must exactly match one Poppler line or
two consecutive Poppler lines, accounting for a split at the Visa
exchange-rate entry. The handwritten wrap triples specify the monetary
row and the previous line in each of the MuPDF and Poppler lists. Both
engines must support the full name. The Sherwin-Williams text layer
can expose the word negative in place of an opening parenthesis.
The answer preparer maps that spelling to the opening mark only in a
complete numeric token ending in a closing parenthesis. The independent
Poppler transcription must confirm the exact resulting row. No reader
output receives this conversion.

The preparer copied individual pages without links. Six page copies
differed in MuPDF RGB output during acquisition. Every page passed
byte-identical 72 dpi Poppler grayscale comparison against the parent
report, with identical MuPDF account labels, signed amounts and boxes.
No claim is made about preservation of color. Repeated preparation
produced byte-identical page PDFs and references. Common errors in
the underlying public PDF text layer remain possible.

The [existing issuer scorer](../forensic_issuers/score.py) runs unchanged
against this panel's manifest. Use the [same accounting and evidence
rules](../forensic_issuers/PROTOCOL.md). The 521 monetary rows contain
1,441 amounts. Repeated normalized labels exclude 67 amounts. The primary
endpoint covers 1,374 signed amounts under unique normalized account
names and reporting years, including 640 negatives. Track the 117
separate dash positions and any claims outside the scored keys.
Report exact_supported, wrong, missing, multiple, physical polarity,
unlocated and unsupported counts alongside exact assignments. The
reference verifier checks evidence using the source words and tests
wrong signs, duplicate claims and ambiguous years. Results cover
selected pages, with no extrapolation to whole files, scans, unrelated
publishers or underlying financial accuracy.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, blake3 1.0.12, Poppler 25.03 and
curl. Prepare private directories. Original files can be supplied
under WORK/raw. The overlap history arguments refer to directories
of prior PDF inputs. Keep the key, raw documents, page copies,
individual projections and logs private.

```sh
umask 077
F=tools/bench/forensic_final
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Project each arm separately on those same layouts, then score together.

```sh
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
