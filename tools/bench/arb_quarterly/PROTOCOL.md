# Quarterly industry accounts

The [source manifest](sources.json) identifies five U.S. Bureau of Economic Analysis third-estimate GDP releases, 2023 Q4, 2024 Q1 through Q3 and 2025 Q2. Append .pdf and .xlsx to each base URL. Each selected page carries all 32 numbered industries and aggregates, including two addenda. The independent reference uses the publisher's companion spreadsheets. Source selection, labels, scoring and exclusions were established without inspecting reader predictions.

Tables 12, 15, 16 and 18 contain signed growth rates. Sixteen pages have three annual columns followed by sixteen quarters grouped by year and seasonal basis. They contribute 9,728 targets, including 2,010 negatives and 57 zeros. Tables 14 and 17 contain levels and changes. Eight pages use fifteen columns. They repeat years and quarters under current dollars, chained dollars and changes from the preceding period. They contribute 3,840 targets, including 171 negatives and one zero. The full panel has 13,568 targets. Four different closing quarters change the grouping of years and the position of partial year spans.

Six of the 30 candidate pages failed a source consistency requirement. In tables 12, 14 and 15 for both Q2 and Q3 of 2024, the printed left ordinal starts 1, 1, 2, 3 and disagrees with the right ordinal. Their identifiers remain unused. Every retained table has matching numeric sequences 1 through 32 on both margins.

## Checks

[Preparation](transactions.py) verifies signed decimal spellings, comma separators, cell positions, right ordinals and ordered alphabetic stubs with MuPDF and Poppler. It checks printed year and quarter centers and the alphanumeric inventory of captions against the workbook. The annual change and the following quarterly change can have the same printed year in separate cells. The check keeps the two cells distinct. Each PDF slice retains all original MuPDF word boxes and passes an 800-pixel grayscale comparison with the original page in Poppler. The canonical answer key SHA-256 is efabecd7c49c6801c5a32eace8720c949d78c90fec3105ac6754b4dd22cef270.

[Overlap screening](overlap.json) found zero exact matches on file bytes, normalized page token sequences or rendered grayscale pages in 14 comparator groups totaling 1,337 files and 1,912 pages. Related BEA publications share design features. Successive releases can repeat historical periods and figures. Report outcomes by release and family. A slot count describes coverage, and the five releases provide correlated observations. This panel measures native PDF transfer within a single publisher.

## Contract

Use the [economic scoring rules](../arb_economic/PROTOCOL.md) and [physical evidence metrics](../forensic_external/PROTOCOL.md). Exact credit requires a unique matching signed value at the correct account and complete heading path. Normalize case, punctuation, spaces and trailing footnote markers 1 and 2 after industries. Preserve unit, adjustment, year, quarter and change qualifiers. An omitted line number is acceptable for a unique label. Conflicting explicit numeric line numbers fail. Strict credit also requires the exact source spelling and sole ownership of the printed amount words. [Oracle tests](check_score.py) exercise label, unit, change, quarter, sign, support and duplication failures. Freeze readers before any scoring and use the same native layout for all three arms.

## Replay

Use Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler 25.03 and curl. Run from the repository root using fresh private locations. Preserve the original PDFs, workbooks, sliced pages, labels, source layouts and reader outputs outside the checkout.

```sh
umask 077
T=tools/bench/arb_quarterly
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/transactions.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
python -B "$T/econ_pair.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
```

The optional overlap screen compares file, normalized page word and grayscale pixel digests with the prior groups listed by overlap.py. Exact screens can miss related sources and revised copies.
