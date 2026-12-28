# U.S. International Investment Position

This evaluation uses the Bureau of Economic Analysis [release pairs](sources.json) from Q2 2024 through Q2 2025 inclusive. Append .pdf and .xlsx to each base URL. Each of the five pairs supplies two complete native PDF pages and two matching workbook sheets. The reference preparer inspected the source material and synthetic controls without any reader predictions. The first candidate pair, Q1 2024, failed source reconciliation. In Table 2 line 22, Other equity, the PDF exchange-rate change prints 0 and the workbook records -0.1. The pair is excluded. The ten retained pages use all 63 account lines.

Table 1 groups quarters by year and includes one or two change periods. Its 2,006 signed amounts include 185 negatives. Table 2 gives opening and closing positions and a decomposition across four levels of column headings. Its 1,781 signed amounts include 415 negatives. The full 3,787 targets include 167 zeros. Another 875 positions contain text, dots, footnotes or a star indicating very small magnitude. A claim against any of those positions is recorded separately. Parenthesized (3) and (4) are footnote references in this series.

## Reference and measurement

[Preparation](transactions.py) expands workbook header spans, verifies header character inventory in MuPDF and checks quarter and grouped-year centers on Table 1 and leaf locations on Table 2. Poppler verifies ordered alphabetic stubs and signed decimal spellings. Every workbook figure formatted to one decimal must match its corresponding MuPDF word and align with the row and column. Single-page slices preserve MuPDF words and boxes and an 800-pixel grayscale Poppler rendering. The canonical key SHA-256 is 6e89ede8aa54b8fef4cd26002524f4e32492b867ce993135843d0b79658146dd.

Apply the [economic contract](../arb_economic/PROTOCOL.md) and [physical checks](../forensic_external/PROTOCOL.md). Preserve the entire heading path after folding punctuation, case, spaces and trailing revision or preliminary letters following a digit. In stubs, strip a terminal footnote 3 or 4 following a letter or closing parenthesis. Full labels and a unique owner are required. Repeated account titles need the correct line number. Strict credit requires unique matching physical support. The [oracle tests](check_score.py) include deliberately swapped opening and closing positions, duplicate claims, missing markers, wrong lines, sign errors and crossed physical references.

[Overlap screening](overlap.json) found zero exact matches on raw files, normalized page tokens or rendered page pixels in 15 comparator groups, including the two earlier arbitration panels. This is a different series from the same agency. The vintages overlap in calendar periods, figures and design. Freeze readers before scoring. Interpret outcomes by publication and family.

## Replay

Use Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler 25.03 and curl. Run from the repository root using fresh private locations. Preserve the original PDFs, workbooks, sliced pages, labels, source layouts and reader outputs outside the checkout.

```sh
umask 077
T=tools/bench/arb_beyond
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/transactions.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
python -B "$T/econ_pair.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
```

The optional overlap screen compares file, normalized page word and grayscale pixel digests with the prior groups listed by overlap.py. Exact screens can miss related sources and revised copies.
