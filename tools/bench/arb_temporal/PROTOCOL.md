# International investment position across time

This prospective study uses full native pages of the U.S. Bureau of Economic Analysis series. The [release manifest](sources.json) supplies base URLs, PDF and workbook hashes, physical page numbers and table numbers. Append .pdf and .xlsx to each base. I selected and verified the reference pages independently of the reader implementations and their output.

## Scope and exclusions

The historical group covers Q3 2022 through Q2 2023, four consecutive Table 1 releases with line IDs printed on both margins. The group has 1,709 targets, 175 negatives and 30 zeros. The Q1 2023 change column includes two tiny amounts marked by asterisks. Table 1 in Q3 2022 has eight value columns and an integer zero in the legend. The other three pages have seven value columns.

The forward group consists of Q3 2025 Table 2, released January 16, 2026, with line IDs on one margin. It contributes 354 targets, 75 negatives and 33 zeros. The PDF prints “Other changes in postion” in its group heading. The workbook spells “position” correctly. [Preparation](transactions.py) checks both spellings and preserves the PDF spelling in the heading key. Correcting the word loses exact credit on the affected paths. The PDF also sets “Exchange-rate” on one line. All workbook amounts still have to match the printed decimals and their coordinates.

The Q3 2025 Table 1 page is an image with a native footer. It fails the native evidence requirement. Attempts to obtain later standalone release pairs and companion spreadsheets for the combined Q4 2025 and Q1 2026 release PDFs did not yield suitable pairs. No OCR fallback, temporary label inference or substitution from other vintages was used. These dates lie outside the earlier [investment position panel](../arb_beyond/PROTOCOL.md). Treat the two groups separately. Layout, release date and table type vary together. Figures and designs can repeat across vintages.

## Contract

Use the [earlier scoring and physical evidence contract](../arb_beyond/PROTOCOL.md). Count every numeric position across all 63 lines of each page. Keep the 268 nonnumeric positions separate. The 2,063 targets include 250 negatives and 63 zeros. The canonical answer key SHA-256 is d1b31be37b045d7034b63283610bce4fcfe0b7509e94a26038213a2bf363929e. [Oracle tests](check_score.py) check sign errors, conflicting printed lines, changed headers, duplicate claims, crossed token ownership, invented values and opening versus closing positions. Use the same native layouts across all frozen readers.

[Overlap screening](overlap.json) found zero matches on file bytes, normalized page tokens or rendered page pixels across 16 prior groups totaling 1,371 files and 1,946 pages. These checks can miss derivative documents.

## Replay

Use Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler 25.03 and curl. Run from the repository root using fresh private locations. Preserve the original PDFs, workbooks, sliced pages, labels, source layouts and reader outputs outside the checkout.

```sh
umask 077
T=tools/bench/arb_temporal
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/transactions.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
python -B "$T/econ_pair.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
```

The optional overlap screen compares file, normalized page word and grayscale pixel digests with the prior groups listed by overlap.py. Exact screens can miss related sources and revised copies.
